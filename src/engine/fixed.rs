//! Default-off candidate source integration. Fixed collections use the same
//! element, text and cumulative work ledgers as ordinary lists in this run.
use super::*;
use crate::matrix_prototype::{MatrixLimits, checked_dimensions};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum FixedKind {
    Numbers,
    Text,
    Matrix,
}
impl FixedKind {
    pub(super) fn description(self) -> &'static str {
        match self {
            Self::Numbers => "array of numbers",
            Self::Text => "array of text",
            Self::Matrix => "matrix",
        }
    }
    pub(super) fn scalar(self) -> Kind {
        if self == Self::Text {
            Kind::Text
        } else {
            Kind::Number
        }
    }
}

pub(super) struct Fill<'a> {
    pub kind: FixedKind,
    pub first: Term<'a>,
    pub second: Option<Term<'a>>,
    pub fill: Term<'a>,
}
pub(super) enum MatrixOperation<'a> {
    Transpose(&'a str),
    Add(&'a str, &'a str),
    Scale(&'a str, Term<'a>),
    Multiply(&'a str, &'a str),
}
pub(super) struct FixedPosition<'a>(pub Term<'a>, pub Option<Term<'a>>);
#[derive(Debug)]
pub(super) struct Fixed {
    pub kind: FixedKind,
    pub first: usize,
    pub columns: usize,
    slots: List<ListElement>,
}

pub(super) fn lookup<'v>(values: &'v Values<'_>, name: &str) -> Result<&'v RefCell<Fixed>, Fault> {
    match values.get(name) {
        Some(Value::Fixed(f)) => Ok(f),
        _ => Err("Expected a fixed collection here.".to_owned().into()),
    }
}

fn count(n: Decimal) -> Result<usize, Fault> {
    n.to_i64()
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| Fault::skippable("Use a nonnegative whole number for the size."))
}

fn one_based(n: Decimal, bound: usize) -> Result<usize, Fault> {
    n.to_i64().and_then(|v| usize::try_from(v).ok()).and_then(|v| v.checked_sub(1))
        .filter(|v| *v < bound)
        .ok_or_else(|| Fault::skippable(format!("Position is outside this dimension (size {bound}); positions start at 1 and must be whole numbers.")))
}

impl Fixed {
    pub(super) fn filled(
        kind: FixedKind,
        first: Decimal,
        second: Option<Decimal>,
        fill: Value,
        budget: &RunBudget,
    ) -> Result<Self, Fault> {
        if fill.kind() != kind.scalar() {
            return Err("The fill value does not match the declared element type."
                .to_owned()
                .into());
        }
        let first = count(first)?;
        let limits = ListLimits::default();
        let columns = second.map(count).transpose()?.unwrap_or(1);
        let len = if kind == FixedKind::Matrix {
            checked_dimensions(
                first,
                columns,
                MatrixLimits {
                    max_elements: limits.max_elements,
                    ..MatrixLimits::default()
                },
            )?
        } else {
            if first > limits.max_elements {
                return Err(format!(
                    "A fixed array may hold at most {} items.",
                    limits.max_elements
                )
                .into());
            }
            first
        };
        let item = list_element(fill)?;
        let text = item.as_text().map_or(0, str::len);
        let bytes = len
            .checked_mul(text)
            .filter(|n| *n <= limits.max_text_bytes)
            .ok_or_else(|| {
                format!(
                    "A fixed collection may hold at most {} text bytes.",
                    limits.max_text_bytes
                )
            })?;
        let cost = bytes
            .checked_add(len)
            .and_then(|v| v.checked_add(1))
            .ok_or_else(|| "Fixed collection work overflowed.".to_owned())?;
        budget.charge_steps(cost).map_err(|e| e.to_string())?;
        let mut slots = List::new_typed(
            if kind == FixedKind::Text {
                ElementKind::Text
            } else {
                ElementKind::Decimal
            },
            limits,
            budget,
        );
        // Drop rolls back any live storage claims on a partial constructor.
        // Cumulative work is intentionally never refunded.
        for _ in 0..len {
            slots.add(item.clone()).map_err(|e| e.to_string())?;
        }
        Ok(Self {
            kind,
            first,
            columns,
            slots,
        })
    }

    pub(super) fn offset(
        &self,
        position: &FixedPosition<'_>,
        values: &Values<'_>,
    ) -> Result<usize, Fault> {
        let row = one_based(position.0.number(values), self.first)?;
        let col = position
            .1
            .as_ref()
            .map(|v| one_based(v.number(values), self.columns))
            .transpose()?
            .unwrap_or(0);
        // checked_dimensions validated nonzero shape and the product at construction.
        Ok(row * self.columns + col)
    }
    pub(super) fn read(&self, offset: usize, budget: &RunBudget) -> Result<Value, Fault> {
        budget.charge_steps(1).map_err(|e| e.to_string())?;
        self.slots
            .get(offset)
            .map(|v| value_from_list_element(v.clone()))
            .map_err(|e| e.to_string().into())
    }
    // An array's backing slots share the ordinary list visit budget. Keep a
    // borrowed view rather than manufacturing an independent collection.
    pub(super) fn try_for_each<E>(
        &self,
        visit: impl FnMut(&ListElement) -> Result<(), E>,
    ) -> Result<(), IterationError<E>> {
        debug_assert!(self.kind != FixedKind::Matrix);
        self.slots.try_for_each(visit)
    }

    pub(super) fn replace(
        &mut self,
        offset: usize,
        value: Value,
        budget: &RunBudget,
    ) -> Result<(), Fault> {
        let item = list_element(value)?;
        budget
            .charge_steps(1 + item.as_text().map_or(0, str::len))
            .map_err(|e| e.to_string())?;
        self.slots
            .replace_at(offset, item)
            .map(|_| ())
            .map_err(|e| e.to_string().into())
    }

    pub(super) fn number_values(&self, budget: &RunBudget) -> Result<Vec<Decimal>, Fault> {
        if !matches!(self.kind, FixedKind::Numbers | FixedKind::Matrix) {
            return Err("Expected a numeric fixed collection.".into());
        }
        budget
            .charge_steps(self.slots.len().saturating_add(1))
            .map_err(|e| e.to_string())?;
        let mut values = Vec::new();
        values
            .try_reserve_exact(self.slots.len())
            .map_err(|_| Fault::from("Could not reserve numeric collection values."))?;
        for index in 0..self.slots.len() {
            let element = self.slots.get(index).map_err(|e| e.to_string())?;
            let ListElement::Decimal(number) = element else {
                return Err(Fault::from("A numeric collection contained a non-number."));
            };
            values.push(*number);
        }
        Ok(values)
    }

    pub(super) fn from_matrix_values(
        rows: usize,
        columns: usize,
        values: Vec<Decimal>,
        budget: &RunBudget,
    ) -> Result<Self, Fault> {
        let limits = ListLimits::default();
        let len = checked_dimensions(
            rows,
            columns,
            MatrixLimits {
                max_elements: limits.max_elements,
                ..MatrixLimits::default()
            },
        )?;
        if values.len() != len {
            return Err(Fault::from(
                "Matrix result does not match its declared shape.",
            ));
        }
        budget
            .charge_steps(len.saturating_add(1))
            .map_err(|e| e.to_string())?;
        let mut slots = List::new_typed(ElementKind::Decimal, limits, budget);
        for number in values {
            slots
                .add(ListElement::Decimal(number))
                .map_err(|e| e.to_string())?;
        }
        Ok(Self {
            kind: FixedKind::Matrix,
            first: rows,
            columns,
            slots,
        })
    }
}

fn matrix_number(matrix: &Fixed, row: usize, column: usize) -> Result<Decimal, Fault> {
    match matrix
        .slots
        .get(row * matrix.columns + column)
        .map_err(|e| e.to_string())?
    {
        ListElement::Decimal(number) => Ok(*number),
        _ => Err("A checked matrix cell must contain a number.".into()),
    }
}

impl MatrixOperation<'_> {
    pub(super) fn evaluate(&self, values: &Values<'_>, budget: &RunBudget) -> Result<Fixed, Fault> {
        let (name, other) = match self {
            Self::Transpose(name) | Self::Scale(name, _) => (*name, None),
            Self::Add(name, other) | Self::Multiply(name, other) => (*name, Some(*other)),
        };
        let source = lookup(values, name)?.borrow();
        let other = other
            .map(|name| lookup(values, name))
            .transpose()?
            .map(RefCell::borrow);
        let (rows, columns, arithmetic_per_cell) = match self {
            Self::Transpose(_) => (source.columns, source.first, 0),
            Self::Scale(_, _) => (source.first, source.columns, 1),
            Self::Add(_, _) => {
                let b = other.as_ref().expect("checked second matrix");
                if (source.first, source.columns) != (b.first, b.columns) {
                    return Err(Fault::skippable(
                        "Matrix addition needs matching row and column counts.",
                    ));
                }
                (source.first, source.columns, 1)
            }
            Self::Multiply(_, _) => {
                let b = other.as_ref().expect("checked second matrix");
                if source.columns != b.first {
                    return Err(Fault::skippable(
                        "Matrix multiplication needs the left column count to equal the right row count.",
                    ));
                }
                let ops = source
                    .columns
                    .checked_mul(2)
                    .ok_or_else(|| "Matrix work exceeds the host limit.".to_owned())?;
                (source.first, b.columns, ops)
            }
        };
        let limits = ListLimits::default();
        let cells = checked_dimensions(
            rows,
            columns,
            MatrixLimits {
                max_elements: limits.max_elements,
                ..MatrixLimits::default()
            },
        )?;
        // Bound work before starting. Charge one output cell and each exact arithmetic operation,
        // including the first addition to zero in a deterministic left-to-right dot product.
        let steps = arithmetic_per_cell
            .checked_add(1)
            .and_then(|n| n.checked_mul(cells))
            .ok_or_else(|| "Matrix work exceeds the host limit.".to_owned())?;
        budget.charge_steps(steps).map_err(|e| e.to_string())?;
        let mut slots = List::new_typed(ElementKind::Decimal, limits, budget);
        let checked = |e| Fault::skippable(decimal_error(e));
        for row in 0..rows {
            for column in 0..columns {
                let n = match self {
                    Self::Transpose(_) => matrix_number(&source, column, row)?,
                    Self::Scale(_, scalar) => matrix_number(&source, row, column)?
                        .checked_mul(scalar.number(values))
                        .map_err(checked)?,
                    Self::Add(_, _) => matrix_number(&source, row, column)?
                        .checked_add(matrix_number(
                            other.as_ref().expect("checked second matrix"),
                            row,
                            column,
                        )?)
                        .map_err(checked)?,
                    Self::Multiply(_, _) => {
                        let b = other.as_ref().expect("checked second matrix");
                        let mut sum = Decimal::from(0);
                        for k in 0..source.columns {
                            let product = matrix_number(&source, row, k)?
                                .checked_mul(matrix_number(b, k, column)?)
                                .map_err(checked)?;
                            sum = sum.checked_add(product).map_err(checked)?;
                        }
                        sum
                    }
                };
                slots
                    .add(ListElement::Decimal(n))
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(Fixed {
            kind: FixedKind::Matrix,
            first: rows,
            columns,
            slots,
        })
    }
}

#[cfg(test)]
mod arithmetic_tests {
    use super::*;
    use crate::list::RunLimits;

    fn populated(budget: &RunBudget) -> Values<'static> {
        let matrix = Fixed::filled(
            FixedKind::Matrix,
            Decimal::from(1),
            Some(Decimal::from(2)),
            Value::Number(Decimal::from(1)),
            budget,
        )
        .unwrap();
        HashMap::from([("grid", Value::Fixed(Rc::new(RefCell::new(matrix))))])
    }

    #[test]
    fn failed_partial_result_releases_shared_storage_but_not_work() {
        let budget = RunBudget::with_limits(RunLimits {
            max_live_elements: 3,
            max_live_text_bytes: 0,
            max_iterations: 100,
        });
        let values = populated(&budget);
        let before = budget.steps();
        let err = MatrixOperation::Scale("grid", Term::Literal(Value::Number(Decimal::from(2))))
            .evaluate(&values, &budget)
            .unwrap_err();
        assert!(!err.skippable);
        assert_eq!(budget.live_elements(), 2);
        assert_eq!(budget.steps() - before, 4);
        assert_eq!(
            matrix_number(&lookup(&values, "grid").unwrap().borrow(), 0, 1).unwrap(),
            Decimal::from(1)
        );
        drop(values);
        assert_eq!(budget.live_elements(), 0);
    }

    #[test]
    fn overflow_in_later_cell_is_atomic() {
        let budget = RunBudget::new();
        let values = populated(&budget);
        lookup(&values, "grid")
            .unwrap()
            .borrow_mut()
            .replace(1, Value::Number(Decimal::from(i64::MAX)), &budget)
            .unwrap();
        let err = MatrixOperation::Scale("grid", Term::Literal(Value::Number(Decimal::from(2))))
            .evaluate(&values, &budget)
            .unwrap_err();
        assert!(err.skippable);
        assert_eq!(budget.live_elements(), 2);
        assert_eq!(
            matrix_number(&lookup(&values, "grid").unwrap().borrow(), 0, 1).unwrap(),
            Decimal::from(i64::MAX)
        );
    }
}
