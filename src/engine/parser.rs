use super::*;
use crate::decimal::{Decimal, DecimalError, MAX_SCALE};
use crate::list::{ElementKind, ListLimits};
use std::collections::HashSet;

#[derive(Clone, Default)]
struct Names<'a> {
    kinds: HashMap<&'a str, Kind>,
    constants: HashSet<&'a str>,
    record_fields: HashMap<&'a str, HashMap<&'a str, Kind>>,
    table_columns: HashMap<&'a str, Vec<(&'a str, Kind)>>,
    task_names: HashSet<&'a str>,
    procedure_names: HashSet<&'a str>,
    tasks: HashMap<&'a str, TaskSignature<'a>>,
}

#[derive(Clone)]
struct TaskSignature<'a> {
    parameters: Vec<TaskParameter<'a>>,
    return_kind: Kind,
}

impl<'a> Names<'a> {
    fn new() -> Self {
        Self::default()
    }

    fn get(&self, name: &str) -> Option<&Kind> {
        self.kinds.get(name)
    }

    fn insert(&mut self, name: &'a str, kind: Kind) -> Option<Kind> {
        self.kinds.insert(name, kind)
    }

    fn contains_key(&self, name: &str) -> bool {
        self.kinds.contains_key(name)
    }

    fn is_constant(&self, name: &str) -> bool {
        self.constants.contains(name)
    }

    fn record_field(&self, record: &str, field: &str) -> Option<Kind> {
        self.record_fields.get(record)?.get(field).copied()
    }
}

fn task_name_suggestion<'a>(names: &Names<'a>, word: &str) -> Option<&'a str> {
    if word.len() > 64 {
        return None;
    }
    let mut suggestion = None;
    for candidate in &names.task_names {
        if one_edit_or_swap(word.as_bytes(), candidate.as_bytes()) {
            if suggestion.is_some() {
                return None;
            }
            suggestion = Some(candidate);
        }
    }
    suggestion.copied()
}
const SMART_QUOTES: [char; 2] = ['“', '”'];
const QUOTE_HELP: &str =
    "Use straight double quotes, like \"Hello\". Replace the curly quotes around the text.";
const BRACKET_HELP: &str = "Add brackets to show which part comes first, like a + (b - c).";
const DIAGNOSTIC_NAME_LIMIT: usize = 32;
const COMMANDS: [&str; 17] = [
    "set", "keep", "show", "ask", "if", "repeat", "while", "for", "try", "fail", "add", "remove",
    "replace", "note", "task", "break", "continue",
];
const START_WORDS: &str = "Start with 'set', 'keep', 'show', 'ask', 'if', 'repeat', 'while', 'for', 'try', 'fail', 'add', 'remove', 'replace', 'break', 'continue', 'note' or 'task'.";
const RESERVED: &[&str] = &[
    "set",
    "keep",
    "while",
    "to",
    "is",
    "show",
    "ask",
    "for",
    "text",
    "number",
    "as",
    "if",
    "otherwise",
    "end",
    "repeat",
    "times",
    "not",
    "more",
    "less",
    "than",
    "at",
    "least",
    "most",
    "yes",
    "no",
    "and",
    "or",
    "with",
    "note",
    "round",
    "places",
    "add",
    "remove",
    "replace",
    "try",
    "fail",
    "break",
    "continue",
    "in",
    "from",
    "down",
    "by",
    "each",
    "contains",
    "starts",
    "ends",
    "uppercase",
    "lowercase",
    "trimmed",
    "every",
    "split",
    "spaces",
    "joined",
    "letter",
    "letters",
    "through",
];

pub(super) fn is_valid_name(name: &str) -> bool {
    if name.is_empty() || RESERVED.contains(&name) {
        return false;
    }
    let bytes = name.as_bytes();
    if !bytes[0].is_ascii_lowercase() || !bytes[bytes.len() - 1].is_ascii_lowercase() {
        return false;
    }
    let mut previous_underscore = false;
    for &byte in bytes {
        if byte == b'_' {
            if previous_underscore {
                return false;
            }
            previous_underscore = true;
        } else if byte.is_ascii_lowercase() {
            previous_underscore = false;
        } else {
            return false;
        }
    }
    true
}

fn is_whole_literal(word: &str) -> bool {
    let digits = word.strip_prefix('-').unwrap_or(word);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_number_literal(word: &str) -> bool {
    is_whole_literal(word) || word.contains('.')
}

/// Spots a number typed with a decimal point or commas, like `2.50` or `1,000`.
fn number_like(word: &str) -> Option<char> {
    let digits = word.strip_prefix('-').unwrap_or(word);
    let mark = digits.chars().find(|c| matches!(c, '.' | ','))?;
    let well_formed = digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.ends_with(|c: char| c.is_ascii_digit())
        && digits.chars().all(|c| c.is_ascii_digit() || c == mark);
    well_formed.then_some(mark)
}

fn name_error(word: &str) -> String {
    if RESERVED.contains(&word) {
        return format!("'{word}' is a reserved word. Choose a name like 'my_name'.");
    }
    match number_like(word) {
        Some('.') => {
            return match Decimal::parse(word) {
                Ok(_) => {
                    format!("'{word}' is a number, so it cannot be a name. Choose a name like 'my_name'.")
                }
                Err(DecimalError::InvalidFormat) => {
                    "Write a number like 5, -3 or 2.50, with digits on both sides of the decimal point."
                        .into()
                }
                Err(DecimalError::ExponentNotSupported) => {
                    "Exponents are not supported. Write the number in full, like 2500 instead of 2.5e3."
                        .into()
                }
                Err(error) => error.to_string(),
            };
        }
        Some(_) => return "Write numbers without commas, like 1000.".into(),
        None => {}
    }
    if !is_number_literal(word)
        && word
            .bytes()
            .any(|byte| matches!(byte, b'+' | b'-' | b'*' | b'/'))
    {
        return "Leave spaces around '+'. Do the same for '-' and '*'.".into();
    }
    if word.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return "Use lowercase letters in names, like 'price' or 'my_name'.".into();
    }
    if word.bytes().any(|byte| byte.is_ascii_digit()) {
        return "Names use lowercase letters and '_' only, not digits. Try 'my_name'.".into();
    }
    "Use lowercase letters, with '_' only between them, like 'my_name'.".into()
}

fn comma_is_grouping(text: &str, index: usize) -> bool {
    let left_start = text[..index]
        .rfind(|character: char| {
            character == ',' || character.is_whitespace() || character == '(' || character == ')'
        })
        .map_or(0, |position| position + 1);
    let right_end = text[index + 1..]
        .find(|character: char| {
            character == ',' || character.is_whitespace() || character == '(' || character == ')'
        })
        .map_or(text.len(), |offset| index + 1 + offset);
    let left = &text[left_start..index];
    let right = &text[index + 1..right_end];
    let has_previous_group = text[..left_start].ends_with(',');
    let valid_left = if has_previous_group {
        left.len() == 3
    } else {
        (1..=3).contains(&left.len())
    };
    valid_left
        && left.bytes().all(|byte| byte.is_ascii_digit())
        && right.len() == 3
        && right.bytes().all(|byte| byte.is_ascii_digit())
}

fn words(mut text: &str) -> Result<Vec<&str>, String> {
    if text.starts_with("```") {
        return Err(
            "Copy only the ViLok code between the Markdown fences; do not include the fences."
                .into(),
        );
    }
    let mut result = Vec::new();
    while !text.is_empty() {
        let size = if let Some(after) = text.strip_prefix('"') {
            // Curly punctuation inside a complete string belongs to the user.
            let end = after.find('"').ok_or_else(|| {
                if after.contains(SMART_QUOTES) {
                    QUOTE_HELP
                } else {
                    "Close the text with a double quote (\")."
                }
            })?;
            if after[..end].chars().any(char::is_control) {
                return Err("Remove control characters from the text.".into());
            }
            end + 2
        } else if text.starts_with('(') || text.starts_with(')') || text.starts_with(',') {
            1
        } else {
            let end = text
                .char_indices()
                .find_map(|(index, character)| {
                    let delimiter = character.is_whitespace()
                        || character == '('
                        || character == ')'
                        || (character == ',' && !comma_is_grouping(text, index));
                    delimiter.then_some(index)
                })
                .unwrap_or(text.len());
            if text[..end].contains(SMART_QUOTES) {
                return Err(QUOTE_HELP.into());
            }
            end
        };
        let (word, rest) = text.split_at(size);
        if word.starts_with('"')
            && !rest.is_empty()
            && !rest.starts_with(|character: char| {
                character.is_whitespace() || character == ')' || character == ','
            })
        {
            return Err("Leave a space after the closing quote.".into());
        }
        result.push(word);
        text = rest.trim_start();
    }
    Ok(result)
}

fn define<'a>(names: &mut Names<'a>, name: &'a str, kind: Kind) -> Result<(), String> {
    if !is_valid_name(name) {
        return Err(name_error(name));
    }
    if names.task_names.contains(name) {
        return Err(format!(
            "'{name}' is a task name. Choose a different name for this value."
        ));
    }
    if let Some(&old) = names.get(name)
        && old != kind
    {
        let message = match (old, kind) {
            (Kind::Text, Kind::Number) | (Kind::Number, Kind::Text) => {
                "cannot switch between text and numbers".to_string()
            }
            _ => format!(
                "cannot change from {} to {}",
                kind_name(old),
                kind_name(kind)
            ),
        };
        return Err(if name.len() <= DIAGNOSTIC_NAME_LIMIT {
            format!("'{name}' {message}. Use a different name.")
        } else {
            format!("This name {message}. Use a different name.")
        });
    }
    names.insert(name, kind);
    Ok(())
}

fn term<'a>(word: &'a str, names: &Names) -> Result<(Term<'a>, Kind), String> {
    if let Some(text) = word.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Ok((Term::Literal(Value::Text(text.into())), Kind::Text));
    }
    if word == "yes" || word == "no" {
        return Ok((Term::Literal(Value::Boolean(word == "yes")), Kind::Boolean));
    }
    if is_whole_literal(word) || word.contains('.') {
        let number = Decimal::parse(word).map_err(|error| error.to_string())?;
        return Ok((Term::Literal(Value::Number(number)), Kind::Number));
    }
    if !is_valid_name(word) {
        return Err(name_error(word));
    }
    if names.task_names.contains(word) {
        return Err(format!(
            "'{word}' is a task, not a value. Call it with 'using' after its name."
        ));
    }
    let kind = names.get(word).ok_or_else(|| {
        if word.len() <= DIAGNOSTIC_NAME_LIMIT {
            format!(
                "'{word}' might have no value here. Set it first on every path, or write \"{word}\" for text."
            )
        } else {
            "This name might have no value here. Set it first on every path, or write the text in double quotes.".into()
        }
    })?;
    if matches!(kind, Kind::Table) {
        return Err("Select a table cell or row count; a table cannot be copied or passed.".into());
    }
    if matches!(kind, Kind::Set(_)) {
        return Err("A set cannot be copied or passed; show it directly or read its size.".into());
    }
    if matches!(kind, Kind::Dictionary(_)) {
        return Err(
            "Read a key before using a dictionary as a value; dictionaries cannot be copied."
                .into(),
        );
    }
    if matches!(kind, Kind::Queue(_)) {
        return Err("Dequeue a scalar; a queue cannot be copied or passed as a value.".into());
    }
    if matches!(kind, Kind::Nested(_)) {
        return Err(
            "Select a scalar leaf; whole nested collections cannot be passed as values.".into(),
        );
    }
    if matches!(kind, Kind::Fixed(_)) {
        return Err("Select an array item or matrix cell; a fixed collection cannot be copied or passed as a value.".into());
    }
    Ok((Term::Name(word), *kind))
}

fn list_kind(name: &str, names: &Names) -> Result<ElementKind, String> {
    match names.get(name) {
        Some(Kind::List(kind)) => Ok(*kind),
        Some(Kind::Text | Kind::Number | Kind::BigDecimal | Kind::Boolean) => Err(format!(
            "'{name}' is not a list. Set it with 'list of' first."
        )),
        Some(Kind::Table) => Err("A table is not an ordinary list.".into()),
        Some(Kind::Tuple(_)) => Err("A tuple is not an ordinary list.".into()),
        Some(Kind::Set(_)) => Err("A set is not an ordinary list.".into()),
        Some(Kind::Dictionary(_)) => Err("A dictionary is not an ordinary list.".into()),
        Some(Kind::Queue(_)) => Err("A queue is not an ordinary list.".into()),
        Some(Kind::Nested(_)) => {
            Err("This is an immutable nested collection, not an ordinary list.".into())
        }
        Some(Kind::Fixed(_)) => Err(format!(
            "'{name}' has a fixed shape, not a list. Read or replace a single entry."
        )),
        Some(Kind::Quantity) => Err("A quantity is not a list.".into()),
        Some(Kind::Record) => Err(format!(
            "'{name}' is a record, not a list. Set it with 'list of' first."
        )),
        None => Err(format!(
            "'{name}' might have no value here. Set it to 'list of' values first."
        )),
    }
}

fn source_element_kind(kind: Kind) -> Option<ElementKind> {
    match kind {
        Kind::Text => Some(ElementKind::Text),
        Kind::Number => Some(ElementKind::Decimal),
        Kind::Boolean => Some(ElementKind::Boolean),
        Kind::Queue(_)
        | Kind::Dictionary(_)
        | Kind::Table
        | Kind::Tuple(_)
        | Kind::Set(_)
        | Kind::Nested(_)
        | Kind::Fixed(_)
        | Kind::List(_)
        | Kind::Record
        | Kind::BigDecimal
        | Kind::Quantity => None,
    }
}

fn source_kind_for_element(kind: ElementKind) -> Kind {
    match kind {
        ElementKind::Text => Kind::Text,
        ElementKind::Number | ElementKind::Decimal => Kind::Number,
        ElementKind::Boolean => Kind::Boolean,
    }
}

fn list_kind_mismatch(expected: ElementKind, found: ElementKind) -> String {
    let describe = |kind| match kind {
        ElementKind::Text => "text",
        ElementKind::Number | ElementKind::Decimal => "numbers",
        ElementKind::Boolean => "yes or no values",
    };
    format!(
        "This list holds {} only, so it cannot also hold {}. Use a separate list for each kind.",
        describe(expected),
        describe(found)
    )
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "text",
        Kind::Number => "numbers",
        Kind::BigDecimal => "big decimals",
        Kind::Quantity => "quantities",
        Kind::Boolean => "yes or no values",
        Kind::List(_) => "lists",
        Kind::Fixed(kind) => kind.description(),
        Kind::Nested(_) => "nested collection",
        Kind::Queue(shape) => shape.description(),
        Kind::Dictionary(_) => "a dictionary",
        Kind::Table => "a table",
        Kind::Tuple(_) => "a tuple",
        Kind::Set(_) => "a set",
        Kind::Record => "records",
    }
}

pub(super) fn kind_name_with_article(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "text",
        Kind::Number => "a number",
        Kind::BigDecimal => "a big decimal",
        Kind::Quantity => "a quantity",
        Kind::Boolean => "a yes/no value",
        Kind::List(_) => "a list",
        Kind::Fixed(kind) => kind.description(),
        Kind::Nested(_) => "nested collection",
        Kind::Queue(shape) => shape.description(),
        Kind::Dictionary(_) => "a dictionary",
        Kind::Table => "a table",
        Kind::Tuple(_) => "a tuple",
        Kind::Set(_) => "a set",
        Kind::Record => "a record",
    }
}

// Experimental literal grammar is deliberately distinct from ordinary lists.
fn nested_tree<'a>(
    parts: &[&'a str],
    pos: &mut usize,
    names: &Names<'_>,
    shape: nested::Shape,
    remaining: usize,
    nodes: &mut usize,
) -> Result<nested::Tree<'a>, String> {
    *nodes += 1;
    if *nodes > crate::list::DEFAULT_MAX_RUN_ELEMENTS {
        return Err("Too many elements in a nested literal.".into());
    }
    if remaining == 0 {
        let word = parts
            .get(*pos)
            .ok_or_else(|| "Expected a scalar leaf.".to_owned())?;
        let (value, kind) = term(word, names)?;
        if kind != shape.scalar() {
            return Err(format!(
                "Nested leaves must be {}.",
                kind_name(shape.scalar())
            ));
        }
        *pos += 1;
        return Ok(nested::Tree::Leaf(value));
    }
    if parts.get(*pos) != Some(&"(") {
        return Err("Open each nested collection with '(' at its declared depth.".into());
    }
    *pos += 1;
    let mut items = Vec::new();
    if parts.get(*pos) == Some(&")") {
        *pos += 1;
        return Ok(nested::Tree::Branch(items));
    }
    loop {
        if items.len() >= ListLimits::default().max_elements {
            return Err("Too many items at this nesting level.".into());
        }
        let child = nested_tree(parts, pos, names, shape, remaining - 1, nodes)?;
        items
            .try_reserve(1)
            .map_err(|_| "Could not reserve space for the nested literal.".to_owned())?;
        items.push(child);
        match parts.get(*pos) {
            Some(&",") => *pos += 1,
            Some(&")") => {
                *pos += 1;
                break;
            }
            _ => {
                return Err(
                    "Separate nested items with a comma and close each group with ')'.".into(),
                );
            }
        }
    }
    Ok(nested::Tree::Branch(items))
}

fn nested_creation<'a>(
    name: &'a str,
    ty: &str,
    depth: &str,
    parts: &[&'a str],
    names: &mut Names<'a>,
) -> Result<Action<'a>, String> {
    let kind = match ty {
        "numbers" => ElementKind::Decimal,
        "text" => ElementKind::Text,
        "booleans" => ElementKind::Boolean,
        _ => return Err("Use numbers, text or booleans as the nested leaf type.".into()),
    };
    let max = crate::nested_collection_prototype::Limits::default().max_depth;
    let depth = depth
        .parse::<usize>()
        .ok()
        .filter(|v| (2..=max).contains(v))
        .ok_or_else(|| format!("Choose a literal nesting depth from 2 to {max}."))?;
    if names.contains_key(name) {
        return Err(format!(
            "'{name}' already exists. Choose a fresh name for this immutable collection."
        ));
    }
    let shape = nested::Shape { kind, depth };
    let mut pos = 0;
    let mut nodes = 0;
    let tree = nested_tree(parts, &mut pos, names, shape, depth, &mut nodes)?;
    if pos != parts.len() {
        return Err("Unexpected words after the nested literal.".into());
    }
    define(names, name, Kind::Nested(shape))?;
    Ok(Action::Set(
        name,
        Expression::NestedMake(Box::new(nested::Spec { shape, tree })),
    ))
}

fn nested_read<'a>(
    parts: &[&'a str],
    pos: &mut usize,
    names: &Names<'_>,
) -> Result<(Expression<'a>, Kind), String> {
    *pos += 2;
    let mut indices = Vec::new();
    loop {
        if indices.len() >= crate::nested_collection_prototype::Limits::default().max_depth {
            return Err("This nested path exceeds the depth limit.".into());
        }
        let index = parts
            .get(*pos)
            .ok_or_else(|| "A path needs one numeric position per level.".to_owned())?;
        indices.push(fixed_number(index, names)?);
        *pos += 1;
        match parts.get(*pos) {
            Some(&",") => *pos += 1,
            Some(&"of") => {
                *pos += 1;
                break;
            }
            _ => return Err("Separate nested positions with commas, then write 'of name'.".into()),
        }
    }
    let name = parts
        .get(*pos)
        .ok_or_else(|| "A path needs a nested collection name after 'of'.".to_owned())?;
    let Some(Kind::Nested(shape)) = names.get(name) else {
        return Err("A leaf path needs a nested collection.".into());
    };
    if indices.len() != shape.depth {
        return Err(format!(
            "This collection needs exactly {} positions.",
            shape.depth
        ));
    }
    *pos += 1;
    Ok((Expression::NestedLeaf(name, indices), shape.scalar()))
}

const NESTED_CANDIDATE: bool = cfg!(feature = "candidate-nested-collections");
const FIXED_CANDIDATE: bool = cfg!(feature = "candidate-fixed-collections");

fn fixed_number<'a>(word: &'a str, names: &Names<'_>) -> Result<Term<'a>, String> {
    let (number, kind) = term(word, names)?;
    if kind != Kind::Number {
        return Err("A position or size needs a number.".into());
    }
    Ok(number)
}

fn fixed_creation<'a>(
    names: &mut Names<'a>,
    name: &'a str,
    kind: FixedKind,
    first: &'a str,
    second: Option<&'a str>,
    fill: &'a str,
) -> Result<Action<'a>, String> {
    // A new declaration cannot resize or replace an existing named collection.
    if names.contains_key(name) {
        return Err(format!(
            "'{name}' already has a value. Choose a new name or replace an entry."
        ));
    }
    let first = fixed_number(first, names)?;
    let second = second.map(|v| fixed_number(v, names)).transpose()?;
    let (fill, found) = term(fill, names)?;
    if found != kind.scalar() {
        return Err(format!(
            "A {} needs {} as its fill.",
            kind.description(),
            kind_name(kind.scalar())
        ));
    }
    define(names, name, Kind::Fixed(kind))?;
    Ok(Action::Set(
        name,
        Expression::FixedFill(Box::new(fixed::Fill {
            kind,
            first,
            second,
            fill,
        })),
    ))
}

fn table_schema<'a, 'n>(
    names: &'n Names<'a>,
    table: &str,
) -> Result<&'n [(&'a str, Kind)], String> {
    names
        .table_columns
        .get(table)
        .map(Vec::as_slice)
        .ok_or_else(|| "Expected a table with a checked schema.".to_string())
}
// The attempted column can be an arbitrary source token. Display only short
// identifier-like names, following the existing diagnostic name limit.
pub(super) fn table_diagnostic_name(name: &str) -> &str {
    if !name.is_empty()
        && name.len() <= DIAGNOSTIC_NAME_LIMIT
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        name
    } else {
        "<name omitted>"
    }
}

fn table_column(names: &Names<'_>, table: &str, column: &str) -> Result<Kind, String> {
    table_schema(names, table)?
        .iter()
        .find_map(|(name, kind)| (*name == column).then_some(*kind))
        .ok_or_else(|| {
            format!(
                "Unknown table column '{}' in '{}'. Check its column declarations.",
                table_diagnostic_name(column),
                table_diagnostic_name(table)
            )
        })
}

fn table_row_number<'a>(word: &'a str, names: &Names<'_>, table: &str) -> Result<Term<'a>, String> {
    let (row, kind) = term(word, names)?;
    if kind != Kind::Number {
        return Err(format!(
            "A row position in '{}' needs a number, got {}. Row positions start at 1.",
            table_diagnostic_name(table),
            kind_name_with_article(kind)
        ));
    }
    Ok(row)
}

fn parse_sign(word: &str) -> Result<Option<Sign>, String> {
    match word {
        "+" => Ok(Some(Sign::Add)),
        "-" => Ok(Some(Sign::Sub)),
        "*" => Ok(Some(Sign::Mul)),
        "/" => Ok(Some(Sign::Div)),
        "with" => Ok(Some(Sign::With)),
        "x" => Err("Use * to multiply.".into()),
        "note" => Err("Write 'note' at the start of a note.".into()),
        _ => Ok(None),
    }
}

// Keep opt-in collection dispatch outside the recursive expression frame so
// enabling several candidates cannot exhaust the stack at the accepted depth.
#[inline(never)]
fn parse_collection_part<'a>(
    parts: &[&'a str],
    pos: &mut usize,
    names: &Names,
) -> Result<Option<(Expression<'a>, Kind)>, String> {
    if cfg!(feature = "candidate-tables") {
        match &parts[*pos..] {
            ["cell", column, "of", "row", row, "of", name, ..] => {
                let kind = table_column(names, name, column)?;
                let row = table_row_number(row, names, name)?;
                *pos += 7;
                return Ok(Some((
                    Expression::TableCell(name, column, Box::new(row)),
                    kind,
                )));
            }
            ["rows", "of", name, ..] if names.get(name) == Some(&Kind::Table) => {
                *pos += 3;
                return Ok(Some((Expression::TableRows(name), Kind::Number)));
            }
            _ => {}
        }
    }
    if cfg!(feature = "candidate-tuples")
        && let ["position", index, "of", name, ..] = &parts[*pos..]
        && let Some(Kind::Tuple(shape)) = names.get(name)
    {
        if !is_whole_literal(index) {
            return Err("A tuple position needs a positive whole-number literal.".into());
        }
        let one = index
            .parse::<usize>()
            .ok()
            .and_then(|n| shape.at(n).map(|kind| (n, kind)))
            .ok_or_else(|| "The tuple has no such position; positions start at one.".to_string())?;
        *pos += 4;
        return Ok(Some((Expression::TupleGet(name, one.0), one.1)));
    }
    if cfg!(feature = "candidate-sets")
        && let ["size", "of", name, ..] = &parts[*pos..]
        && matches!(names.get(name), Some(Kind::Set(_)))
    {
        *pos += 3;
        return Ok(Some((Expression::SetSize(name), Kind::Number)));
    }
    if NESTED_CANDIDATE {
        match &parts[*pos..] {
            ["leaf", "at", ..] => return nested_read(parts, pos, names).map(Some),
            ["length", "of", name, ..] if matches!(names.get(name), Some(Kind::Nested(_))) => {
                *pos += 3;
                return Ok(Some((Expression::NestedLength(name), Kind::Number)));
            }
            _ => {}
        }
    }
    if FIXED_CANDIDATE {
        match &parts[*pos..] {
            ["cell", row, ",", col, "of", name, ..] => {
                if names.get(name) != Some(&Kind::Fixed(FixedKind::Matrix)) {
                    return Err("Select a cell from a matrix.".into());
                }
                let position =
                    FixedPosition(fixed_number(row, names)?, Some(fixed_number(col, names)?));
                *pos += 6;
                return Ok(Some((
                    Expression::FixedGet(name, Box::new(position)),
                    Kind::Number,
                )));
            }
            [axis @ ("rows" | "columns"), "of", name, ..]
                if names.get(name) == Some(&Kind::Fixed(FixedKind::Matrix)) =>
            {
                *pos += 3;
                return Ok(Some((
                    Expression::FixedExtent(name, *axis == "columns"),
                    Kind::Number,
                )));
            }
            ["length", "of", name, ..]
                if matches!(
                    names.get(name),
                    Some(Kind::Fixed(FixedKind::Numbers | FixedKind::Text))
                ) =>
            {
                *pos += 3;
                return Ok(Some((Expression::FixedExtent(name, false), Kind::Number)));
            }
            ["item", idx, "of", name, ..]
                if matches!(
                    names.get(name),
                    Some(Kind::Fixed(FixedKind::Numbers | FixedKind::Text))
                ) =>
            {
                let Some(Kind::Fixed(kind)) = names.get(name) else {
                    unreachable!()
                };
                *pos += 4;
                return Ok(Some((
                    Expression::FixedGet(
                        name,
                        Box::new(FixedPosition(fixed_number(idx, names)?, None)),
                    ),
                    kind.scalar(),
                )));
            }
            _ => {}
        }
    }
    Ok(None)
}

fn parse_part<'a>(
    parts: &[&'a str],
    pos: &mut usize,
    names: &Names,
    depth: usize,
) -> Result<(Expression<'a>, Kind), String> {
    if depth > 32 {
        return Err("Too many brackets inside each other. Use at most 32 levels.".into());
    }
    let Some(&token) = parts.get(*pos) else {
        return Err("Expected a value after the sign.".into());
    };
    if let Some(part) = parse_collection_part(parts, pos, names)? {
        return Ok(part);
    }
    if token == "(" {
        if depth == 32 {
            return Err("Too many brackets inside each other. Use at most 32 levels.".into());
        }
        let start = *pos + 1;
        let mut nested = 1usize;
        let mut close = None;
        let mut cursor = start;
        while cursor < parts.len() {
            match parts[cursor] {
                "(" => {
                    nested += 1;
                    if depth + nested > 32 {
                        return Err(
                            "Too many brackets inside each other. Use at most 32 levels.".into(),
                        );
                    }
                }
                ")" => {
                    nested -= 1;
                    if nested == 0 {
                        close = Some(cursor);
                        break;
                    }
                }
                _ => {}
            }
            cursor += 1;
        }
        let close = close.ok_or_else(|| "Close this '(' with ')'.".to_string())?;
        if close == start {
            return Err("Brackets need a value inside, like (1 + 2).".into());
        }
        let (inner, kind) = grouped_expression(&parts[start..close], names, depth + 1)?;
        *pos = close + 1;
        Ok((inner, kind))
    } else {
        parse_atom_part(parts, pos, names, depth, token)
    }
}

// Ordinary parenthesis recursion should not retain the large atom-dispatch frame.
// This matters on platforms with smaller default test-thread stacks.
#[inline(never)]
fn parse_atom_part<'a>(
    parts: &[&'a str],
    pos: &mut usize,
    names: &Names,
    depth: usize,
    token: &'a str,
) -> Result<(Expression<'a>, Kind), String> {
    if token == ")" {
        Err("Remove the extra ')' or add '(' before it.".into())
    } else if token == "-" {
        Err("Expected a value before '-'. For a negative number, write -3 with no space.".into())
    } else if matches!(token, "+" | "*" | "/" | "with") {
        Err("Expected a value before the sign.".into())
    } else if cfg!(feature = "candidate-big-decimal")
        && token == "big"
        && parts.get(*pos + 1) == Some(&"decimal")
    {
        *pos += 2;
        let (part, kind) = parse_part(parts, pos, names, depth + 1)?;
        if kind != Kind::Text {
            return Err("Use text after 'big decimal', like 'big decimal \"1.25\"'.".into());
        }
        Ok((Expression::BigFromText(Box::new(part)), Kind::BigDecimal))
    } else if cfg!(feature = "candidate-big-decimal")
        && token == "divide"
        && parts
            .get(*pos + 1)
            .is_some_and(|t| !matches!(*t, "+" | "-" | "*" | "/" | "with" | ")" | "by" | "to"))
    {
        *pos += 1;
        let (a, ak) = parse_part(parts, pos, names, depth + 1)?;
        if parts.get(*pos) != Some(&"by") {
            return Err("Use 'divide a by b to 3 decimal places'.".into());
        }
        *pos += 1;
        let (b, bk) = parse_part(parts, pos, names, depth + 1)?;
        if ak != Kind::BigDecimal || bk != Kind::BigDecimal {
            return Err("Explicit-precision division needs two big decimals.".into());
        }
        if parts.get(*pos) != Some(&"to")
            || parts.get(*pos + 2..*pos + 4) != Some(&["decimal", "places"])
        {
            return Err(
                "Choose a whole number of decimal places, like 'to 3 decimal places'.".into(),
            );
        }
        let places = parts
            .get(*pos + 1)
            .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|p| *p <= BigLimits::default().places)
            .ok_or_else(|| {
                "The requested precision is outside the host's decimal place limit.".to_string()
            })?;
        *pos += 4;
        Ok((
            Expression::BigDivide(Box::new(a), Box::new(b), places),
            Kind::BigDecimal,
        ))
    } else if token == "type" && parts.get(*pos + 1) == Some(&"of") {
        *pos += 2;
        let Some(&value) = parts.get(*pos) else {
            return Err("Add a value after 'type of', like 'type of age'.".into());
        };
        let (operand, kind) = term(value, names)?;
        let name = match operand {
            Term::Name(name) => Some(name),
            Term::Literal(_) => None,
        };
        *pos += 1;
        Ok((Expression::TypeOf(kind, name), Kind::Text))
    } else if token == "absolute"
        && parts.get(*pos..=*pos + 2) == Some(&["absolute", "value", "of"])
    {
        *pos += 3;
        if *pos == parts.len() {
            return Err(
                "Add a number after 'absolute value of', like 'absolute value of price'.".into(),
            );
        }
        let (value, kind) = parse_part(parts, pos, names, depth + 1)?;
        if kind != Kind::Number {
            return Err("Use 'absolute value of' with a number.".into());
        }
        Ok((Expression::Absolute(Box::new(value)), Kind::Number))
    } else if token == "square"
        && parts.get(*pos + 1) == Some(&"root")
        && parts.get(*pos + 2) == Some(&"of")
    {
        *pos += 3;
        if *pos == parts.len() {
            return Err("Add a number after 'square root of', like 'square root of 81'.".into());
        }
        let (value, kind) = parse_part(parts, pos, names, depth + 1)?;
        if kind != Kind::Number {
            return Err("Use 'square root of' with a number.".into());
        }
        Ok((Expression::SquareRoot(Box::new(value)), Kind::Number))
    } else if token == "remainder" && parts.get(*pos + 1) == Some(&"of") {
        *pos += 2;
        if *pos == parts.len() {
            return Err(
                "Add a number after 'remainder of', like 'remainder of 10 divided by 3'.".into(),
            );
        }
        let (left, left_kind) = parse_part(parts, pos, names, depth + 1)?;
        if left_kind != Kind::Number {
            return Err("Use numbers with 'remainder of ... divided by ...'.".into());
        }
        if parts.get(*pos..*pos + 2) != Some(&["divided", "by"]) {
            return Err("Write 'remainder of 10 divided by 3'.".into());
        }
        *pos += 2;
        if *pos == parts.len() {
            return Err(
                "Add a number after 'divided by', like 'remainder of 10 divided by 3'.".into(),
            );
        }
        let (right, right_kind) = parse_part(parts, pos, names, depth + 1)?;
        if right_kind != Kind::Number {
            return Err("Use numbers with 'remainder of ... divided by ...'.".into());
        }
        Ok((
            Expression::Remainder(Box::new(left), Box::new(right)),
            Kind::Number,
        ))
    } else if matches!(token, "smaller" | "larger") && parts.get(*pos + 1) == Some(&"of") {
        let smaller = token == "smaller";
        *pos += 2;
        let (left, left_kind) = parse_part(parts, pos, names, depth + 1)?;
        if left_kind != Kind::Number {
            return Err("Use numbers with 'smaller of' or 'larger of'.".into());
        }
        if parts.get(*pos) != Some(&",") {
            return Err("Put a comma between the numbers, like 'smaller of price, 10'.".into());
        }
        *pos += 1;
        if *pos == parts.len() {
            return Err("Add a number after the comma, like 'smaller of price, 10'.".into());
        }
        let (right, right_kind) = parse_part(parts, pos, names, depth + 1)?;
        if right_kind != Kind::Number {
            return Err("Use numbers with 'smaller of' or 'larger of'.".into());
        }
        Ok((
            if smaller {
                Expression::Smaller(Box::new(left), Box::new(right))
            } else {
                Expression::Larger(Box::new(left), Box::new(right))
            },
            Kind::Number,
        ))
    } else if token == "error" && parts.get(*pos + 1) == Some(&"message") {
        *pos += 2;
        Ok((Expression::ErrorMessage, Kind::Text))
    } else if matches!(token, "number" | "text" | "boolean") && parts.get(*pos + 1) == Some(&"from")
    {
        let convert_to_number = token == "number";
        let convert_to_boolean = token == "boolean";
        *pos += 2;
        if *pos == parts.len() {
            return Err(if convert_to_number {
                "Add text after 'number from', like 'number from \"12.50\"'.".into()
            } else if convert_to_boolean {
                "Add text after 'boolean from', like 'boolean from answer'.".into()
            } else {
                "Add a number after 'text from', like 'text from price'.".into()
            });
        }
        let (value, kind) = parse_part(parts, pos, names, depth + 1)?;
        if (convert_to_number || convert_to_boolean) && kind != Kind::Text {
            return Err(if convert_to_number {
                "'number from' needs text, like 'number from \"12.50\"'.".into()
            } else {
                "'boolean from' needs text, like 'boolean from \"yes\"'.".into()
            });
        }
        if token == "text" && kind == Kind::Boolean {
            return Ok((Expression::TextFromBoolean(Box::new(value)), Kind::Text));
        }
        if token == "text" && !matches!(kind, Kind::Number | Kind::BigDecimal) {
            return Err("'text from' needs a number, like 'text from price'.".into());
        }
        if convert_to_boolean {
            return Ok((Expression::BooleanFromText(Box::new(value)), Kind::Boolean));
        }
        Ok((
            if convert_to_number {
                Expression::NumberFromText(Box::new(value))
            } else {
                Expression::TextFromNumber(Box::new(value))
            },
            if convert_to_number {
                Kind::Number
            } else {
                Kind::Text
            },
        ))
    } else if token == "length" && parts.get(*pos + 1) == Some(&"of") {
        if let Some(&name) = parts.get(*pos + 2)
            && matches!(names.get(name), Some(Kind::List(_)))
        {
            *pos += 3;
            return Ok((Expression::ListLength(name), Kind::Number));
        }
        *pos += 2;
        if *pos == parts.len() {
            return Err(
                "Write 'length of name' to count the letters in text or the items in a list."
                    .into(),
            );
        }
        let start = *pos;
        let (value, kind) = parse_part(parts, pos, names, depth + 1)?;
        if kind != Kind::Text {
            let shown = if *pos == start + 1 {
                parts[start].to_string()
            } else {
                "This value".to_string()
            };
            return Err(format!(
                "'length of' works on text or a list. {shown} is {}.",
                kind_name_with_article(kind)
            ));
        }
        Ok((Expression::TextLength(Box::new(value)), Kind::Number))
    } else if matches!(token, "uppercase" | "lowercase") {
        if parts.get(*pos + 1) != Some(&"of") {
            return Err(format!(
                "Write '{token} of name', like '{token} of \"Sam\"'."
            ));
        }
        let upper = token == "uppercase";
        *pos += 2;
        if *pos == parts.len() {
            return Err(format!(
                "Add text after '{token} of', like '{token} of \"Sam\"'."
            ));
        }
        let (value, kind) = parse_part(parts, pos, names, depth + 1)?;
        if kind != Kind::Text {
            return Err(format!(
                "'{token} of' works on text. Use 'text from' to turn a number into text first."
            ));
        }
        Ok((
            if upper {
                Expression::Uppercase(Box::new(value))
            } else {
                Expression::Lowercase(Box::new(value))
            },
            Kind::Text,
        ))
    } else if token == "trimmed" {
        *pos += 1;
        if *pos == parts.len() {
            return Err("Add text after 'trimmed', like 'trimmed answer'.".into());
        }
        let (value, kind) = parse_part(parts, pos, names, depth + 1)?;
        if kind != Kind::Text {
            return Err(
                "'trimmed' works on text. Use 'text from' to turn a number into text first.".into(),
            );
        }
        Ok((Expression::Trimmed(Box::new(value)), Kind::Text))
    } else if token == "padded" && matches!(parts.get(*pos + 1), Some(&"left" | &"right")) {
        let left = parts[*pos + 1] == "left";
        *pos += 2;
        if *pos == parts.len() {
            return Err("Add text to pad, like 'padded left \"Ada\" to 5'.".into());
        }
        let (text, text_kind) = parse_part(parts, pos, names, depth + 1)?;
        if text_kind != Kind::Text {
            return Err("Text padding needs text to pad.".into());
        }
        if parts.get(*pos) != Some(&"to") {
            return Err("Write 'padded left \"Ada\" to 5' or 'padded right \"Ada\" to 5'.".into());
        }
        *pos += 1;
        if *pos == parts.len() {
            return Err("Add a whole-number width after 'to'.".into());
        }
        let (width, width_kind) = parse_part(parts, pos, names, depth + 1)?;
        if width_kind != Kind::Number {
            return Err("Text padding needs 0 or a positive whole-number width.".into());
        }
        Ok((
            Expression::TextPad(Box::new(text), Box::new(width), left),
            Kind::Text,
        ))
    } else if token == "remove" {
        *pos += 1;
        if *pos == parts.len() {
            return Err("Add text to remove, like 'remove \"a\" from name'.".into());
        }
        let (remove, remove_kind) = parse_part(parts, pos, names, depth + 1)?;
        if remove_kind != Kind::Text {
            return Err("Use text with 'remove ... from ...'.".into());
        }
        if parts.get(*pos) != Some(&"from") {
            return Err("Write 'remove \"a\" from name'.".into());
        }
        *pos += 1;
        if *pos == parts.len() {
            return Err("Add the text to change after 'from'.".into());
        }
        let (text, text_kind) = parse_part(parts, pos, names, depth + 1)?;
        if text_kind != Kind::Text {
            return Err("'remove' can only change text.".into());
        }
        Ok((
            Expression::TextRemove(Box::new(text), Box::new(remove)),
            Kind::Text,
        ))
    } else if token == "before" || token == "after" {
        *pos += 1;
        if *pos == parts.len() {
            return Err(format!(
                "Add a separator after '{token}', like '{token} \",\" in row'."
            ));
        }
        let (separator, separator_kind) = parse_part(parts, pos, names, depth + 1)?;
        if separator_kind != Kind::Text {
            return Err(format!("The separator after '{token}' must be text."));
        }
        if parts.get(*pos) != Some(&"in") {
            return Err(format!("Write '{token} \",\" in row'."));
        }
        *pos += 1;
        if *pos == parts.len() {
            return Err(format!("Add text after 'in', like '{token} \",\" in row'."));
        }
        let (text, text_kind) = parse_part(parts, pos, names, depth + 1)?;
        if text_kind != Kind::Text {
            return Err(format!("'{token}' works on text."));
        }
        let expression = if token == "before" {
            Expression::TextBefore(Box::new(text), Box::new(separator))
        } else {
            Expression::TextAfter(Box::new(text), Box::new(separator))
        };
        Ok((expression, Kind::Text))
    } else if token == "split" {
        *pos += 1;
        if *pos == parts.len() {
            return Err("Write 'split row at \",\"' or 'split sentence at spaces'.".into());
        }
        let (value, kind) = parse_part(parts, pos, names, depth + 1)?;
        if kind != Kind::Text {
            return Err(
                "'split' works on text. Use 'text from' to turn a number into text first.".into(),
            );
        }
        if parts.get(*pos) != Some(&"at") {
            return Err("Add 'at' and where to split, like 'split row at \",\"'.".into());
        }
        *pos += 1;
        if parts.get(*pos) == Some(&"spaces") {
            *pos += 1;
            return Ok((
                Expression::Split(Box::new(value), None),
                Kind::List(ElementKind::Text),
            ));
        }
        if *pos == parts.len() {
            return Err(
                "Add where to split after 'at', like 'split row at \",\"' or 'at spaces'.".into(),
            );
        }
        let (separator, separator_kind) = parse_part(parts, pos, names, depth + 1)?;
        if separator_kind != Kind::Text {
            return Err("Split at text, like 'split row at \",\"'.".into());
        }
        if is_empty_text_literal(&separator) {
            return Err("Split at something with at least one character, like \",\".".into());
        }
        Ok((
            Expression::Split(Box::new(value), Some(Box::new(separator))),
            Kind::List(ElementKind::Text),
        ))
    } else if matches!(token, "letter" | "letters") {
        letter_form(parts, pos, names, depth)
    } else if token == "first"
        && parts.get(*pos + 1) == Some(&"letter")
        && parts.get(*pos + 2) == Some(&"of")
    {
        *pos += 3;
        if *pos == parts.len() {
            return Err("Add text after 'first letter of', like 'first letter of name'.".into());
        }
        let (text, kind) = parse_part(parts, pos, names, depth + 1)?;
        if kind != Kind::Text {
            return Err(
                "'first letter of' works on text. Use 'text from' to turn a number into text first."
                    .into(),
            );
        }
        Ok((Expression::FirstLetter(Box::new(text)), Kind::Text))
    } else if token == "last"
        && parts.get(*pos + 1) == Some(&"letter")
        && parts.get(*pos + 2) == Some(&"of")
    {
        *pos += 3;
        if *pos == parts.len() {
            return Err("Add text after 'last letter of', like 'last letter of name'.".into());
        }
        let (text, kind) = parse_part(parts, pos, names, depth + 1)?;
        if kind != Kind::Text {
            return Err(
                "'last letter of' works on text. Use 'text from' to turn a number into text first."
                    .into(),
            );
        }
        Ok((Expression::LastLetter(Box::new(text)), Kind::Text))
    } else if matches!(token, "upper" | "lower")
        && parts.get(*pos + 1..=*pos + 2) == Some(&["case", "of"])
    {
        Err(format!("Write '{token}case' as one word."))
    } else if token == "copy" && parts.get(*pos + 1) == Some(&"of") {
        *pos += 2;
        let Some(&name) = parts.get(*pos) else {
            return Err("Add a list after 'copy of', like 'copy of scores'.".into());
        };
        let kind = list_kind(name, names)?;
        *pos += 1;
        Ok((Expression::ListCopy(name), Kind::List(kind)))
    } else if token == "reverse"
        && parts
            .get(*pos + 1)
            .is_some_and(|word| !matches!(*word, "+" | "-" | "*" | "/" | "with"))
    {
        *pos += 1;
        let Some(&name) = parts.get(*pos) else {
            return Err("Add a list after 'reverse', like 'reverse scores'.".into());
        };
        let kind = list_kind(name, names)?;
        *pos += 1;
        Ok((Expression::ListReverse(name), Kind::List(kind)))
    } else if token == "combine"
        && parts.get(*pos + 1).is_some()
        && parts.get(*pos + 2) == Some(&"with")
    {
        *pos += 1;
        let Some(&left) = parts.get(*pos) else {
            return Err("Write 'combine first with second'.".into());
        };
        let left_kind = list_kind(left, names)?;
        *pos += 1;
        if parts.get(*pos) != Some(&"with") {
            return Err("Write 'combine first with second'.".into());
        }
        *pos += 1;
        let Some(&right) = parts.get(*pos) else {
            return Err(
                "Add the second list after 'with', like 'combine first with second'.".into(),
            );
        };
        let right_kind = list_kind(right, names)?;
        if source_kind_for_element(left_kind) != source_kind_for_element(right_kind) {
            return Err("Combine two lists only when they hold the same kind of value.".into());
        }
        *pos += 1;
        Ok((Expression::ListCombine(left, right), Kind::List(left_kind)))
    } else if token == "sorted"
        && parts
            .get(*pos + 1)
            .is_some_and(|word| !matches!(*word, "+" | "-" | "*" | "/" | "with"))
    {
        *pos += 1;
        let Some(&name) = parts.get(*pos) else {
            return Err("Add a list after 'sorted', like 'sorted scores'.".into());
        };
        let kind = list_kind(name, names)?;
        if matches!(kind, ElementKind::Boolean) {
            return Err("Only text or numeric lists can be sorted.".into());
        }
        *pos += 1;
        Ok((Expression::ListSort(name), Kind::List(kind)))
    } else if token == "unique"
        && parts
            .get(*pos + 1)
            .is_some_and(|word| !matches!(*word, "+" | "-" | "*" | "/" | "with"))
    {
        *pos += 1;
        let Some(&name) = parts.get(*pos) else {
            return Err("Add a list after 'unique', like 'unique scores'.".into());
        };
        let kind = list_kind(name, names)?;
        *pos += 1;
        Ok((Expression::ListUnique(name), Kind::List(kind)))
    } else if token == "items" && parts.get(*pos + 2) == Some(&"through") {
        *pos += 1;
        let Some(&start_word) = parts.get(*pos) else {
            return Err("Write 'items 2 through 4 of scores'.".into());
        };
        let (start, start_kind) = term(start_word, names)?;
        if start_kind != Kind::Number {
            return Err("The first item position must be a positive whole number.".into());
        }
        *pos += 1;
        if parts.get(*pos) != Some(&"through") {
            return Err("Use 'through', like 'items 2 through 4 of scores'.".into());
        }
        *pos += 1;
        let Some(&end_word) = parts.get(*pos) else {
            return Err("Add the last item position after 'through'.".into());
        };
        let (end, end_kind) = term(end_word, names)?;
        if end_kind != Kind::Number {
            return Err("The last item position must be a positive whole number.".into());
        }
        *pos += 1;
        if parts.get(*pos) != Some(&"of") {
            return Err("Write 'items 2 through 4 of scores'.".into());
        }
        *pos += 1;
        let Some(&name) = parts.get(*pos) else {
            return Err("Add the list name after 'of'.".into());
        };
        let kind = list_kind(name, names)?;
        *pos += 1;
        Ok((Expression::ListRange(name, start, end), Kind::List(kind)))
    } else if token == "position" && parts.get(*pos + 1) == Some(&"of") {
        *pos += 2;
        let (value, value_kind) = parse_part(parts, pos, names, depth + 1)?;
        if parts.get(*pos) != Some(&"in") {
            return Err(
                "Write 'position of value in a list or text', like 'position of 20 in scores'."
                    .into(),
            );
        }
        *pos += 1;
        let Some(&name) = parts.get(*pos) else {
            return Err("Add the list name after 'in'.".into());
        };
        let (expression, result_kind) = match names.get(name) {
            Some(Kind::Text) if value_kind == Kind::Text => (
                Expression::TextPosition(Box::new(value), name),
                Kind::Number,
            ),
            Some(Kind::Text) => {
                return Err("The search text must also be text.".into());
            }
            Some(Kind::List(kind)) if source_kind_for_element(*kind) == value_kind => (
                Expression::ListPosition(Box::new(value), name),
                Kind::Number,
            ),
            Some(Kind::List(_)) => {
                return Err("The search value must match the list kind.".into());
            }
            _ => {
                return Err(format!(
                    "'{name}' is not a list or text to search. Set it to a list or text first."
                ));
            }
        };
        *pos += 1;
        Ok((expression, result_kind))
    } else if token == "count" && parts.get(*pos + 2) == Some(&"in") {
        *pos += 1;
        let (value, value_kind) = parse_part(parts, pos, names, depth + 1)?;
        if parts.get(*pos) != Some(&"in") {
            return Err("Write 'count value in a list or text', like 'count 20 in scores'.".into());
        }
        *pos += 1;
        let Some(&name) = parts.get(*pos) else {
            return Err("Add the list name after 'in'.".into());
        };
        let expression = match names.get(name) {
            Some(Kind::Text) if value_kind == Kind::Text => {
                Expression::TextCount(Box::new(value), name)
            }
            Some(Kind::Text) => {
                return Err("The searched text must also be text.".into());
            }
            Some(Kind::List(kind)) if source_kind_for_element(*kind) == value_kind => {
                Expression::ListCount(Box::new(value), name)
            }
            Some(Kind::List(_)) => {
                return Err("The counted value must match the list kind.".into());
            }
            _ => {
                return Err(format!(
                    "'{name}' is not a list or text to search. Set it to a list or text first."
                ));
            }
        };
        *pos += 1;
        Ok((expression, Kind::Number))
    } else if token == "percentile" && parts.get(*pos + 2) == Some(&"of") {
        let Some([_, rank, "of", name]) = parts.get(*pos..=*pos + 3) else {
            return Err("Write 'percentile 90 of scores' with a numeric list.".into());
        };
        let (rank, kind) = term(rank, names)?;
        if kind != Kind::Number {
            return Err("The percentile must be a whole number from 0 through 100.".into());
        }
        if !matches!(
            list_kind(name, names)?,
            ElementKind::Number | ElementKind::Decimal
        ) {
            return Err("Percentiles work only on numeric lists.".into());
        }
        *pos += 4;
        Ok((
            Expression::ListStatistic(name, statistics::Statistic::Percentile(rank)),
            Kind::Number,
        ))
    } else if matches!(token, "median" | "spread" | "modes")
        && parts.get(*pos + 1) == Some(&"of")
        && !parts
            .get(*pos + 2)
            .is_some_and(|name| names.get(name) == Some(&Kind::Record))
    {
        let name = *parts
            .get(*pos + 2)
            .ok_or_else(|| format!("Add a numeric list after '{token} of'."))?;
        if !matches!(
            list_kind(name, names)?,
            ElementKind::Number | ElementKind::Decimal
        ) {
            return Err(format!("'{token} of' works only on numeric lists."));
        }
        *pos += 3;
        if token == "modes" {
            return Ok((
                Expression::ListModes(name),
                Kind::List(list_kind(name, names)?),
            ));
        }
        let operation = if token == "median" {
            statistics::Statistic::Median
        } else {
            statistics::Statistic::Spread
        };
        Ok((Expression::ListStatistic(name, operation), Kind::Number))
    } else if matches!(token, "sum" | "minimum" | "maximum" | "average")
        && parts.get(*pos + 1) == Some(&"of")
    {
        let operation = token;
        *pos += 2;
        let Some(&name) = parts.get(*pos) else {
            return Err(format!("Add a numeric list after '{operation} of'."));
        };
        let kind = list_kind(name, names)?;
        if !matches!(kind, ElementKind::Number | ElementKind::Decimal) {
            return Err(format!("'{operation} of' works only on numeric lists."));
        }
        *pos += 1;
        let expression = match operation {
            "sum" => Expression::ListSum(name),
            "minimum" => Expression::ListMinimum(name),
            "maximum" => Expression::ListMaximum(name),
            "average" => Expression::ListAverage(name),
            _ => unreachable!("operation was checked"),
        };
        Ok((expression, Kind::Number))
    } else if matches!(token, "first" | "last") && parts.get(*pos + 1) == Some(&"item") {
        let first = token == "first";
        if parts.get(*pos + 2) != Some(&"of") {
            return Err(format!(
                "Write '{token} item of basket' to read an item from a list."
            ));
        }
        let Some(&name) = parts.get(*pos + 3) else {
            return Err("Add the list name after 'of'.".into());
        };
        let kind = list_kind(name, names)?;
        *pos += 4;
        Ok((
            Expression::ListEnd(name, first),
            source_kind_for_element(kind),
        ))
    } else if token == "item" && parts.get(*pos + 2) == Some(&"of") {
        let Some([_, index, "of", name]) = parts.get(*pos..=*pos + 3) else {
            return Err("Write 'item 1 of basket' to read an item from a list.".into());
        };
        let (index, index_kind) = term(index, names)?;
        if index_kind != Kind::Number {
            return Err("Use a positive whole number for an item number, like 1.".into());
        }
        let kind = list_kind(name, names)?;
        *pos += 4;
        Ok((
            Expression::ListItem(name, index),
            source_kind_for_element(kind),
        ))
    } else if let Some([_, "of", record]) = parts.get(*pos..=*pos + 2)
        && parts[*pos] == "fields"
        && matches!(names.get(record), Some(Kind::Record))
    {
        *pos += 3;
        Ok((
            Expression::RecordFields(record),
            Kind::List(ElementKind::Text),
        ))
    } else if let Some([field, "of", record]) = parts.get(*pos..=*pos + 2)
        && matches!(names.get(record), Some(Kind::Record))
    {
        let Some(kind) = names.record_field(record, field) else {
            return Err(format!(
                "This record does not have a field named '{field}'. Check the field names in its record."
            ));
        };
        *pos += 3;
        Ok((Expression::RecordField(record, field), kind))
    } else if token == "note" {
        Err("Write 'note' at the start of a note.".into())
    } else if parts.get(*pos + 1..=*pos + 2) == Some(&["joined", "by"]) {
        let Some(Kind::List(element_kind)) = names.get(token).copied() else {
            return Err(format!(
                "'joined by' works on a list name, like 'fruits joined by \", \"'. '{token}' is not a list."
            ));
        };
        if element_kind == ElementKind::Boolean {
            return Err("'joined by' works on lists of text or numbers.".into());
        }
        *pos += 3;
        if *pos == parts.len() {
            return Err("Add the text to put between items, like 'joined by \", \"'.".into());
        }
        let (separator, kind) = parse_part(parts, pos, names, depth + 1)?;
        if kind != Kind::Text {
            return Err("Put text between the items, like 'joined by \", \"'.".into());
        }
        Ok((Expression::Joined(token, Box::new(separator)), Kind::Text))
    } else {
        let (value, kind) = term(token, names)?;
        *pos += 1;
        if kind == Kind::Text && parts.get(*pos..=*pos + 2) == Some(&["repeated", "x", "times"]) {
            return Err(
                "Write '\"Ha\" repeated 3 times'. Put a whole-number count after 'repeated'."
                    .into(),
            );
        }
        if kind == Kind::Text && parts.get(*pos) == Some(&"repeated") {
            *pos += 1;
            if *pos == parts.len() {
                return Err(
                    "Add a whole-number count after 'repeated', like '\"Ha\" repeated 3 times'."
                        .into(),
                );
            }
            let (count, count_kind) = parse_part(parts, pos, names, depth + 1)?;
            if count_kind != Kind::Number {
                return Err("Use a whole-number repeat count for text.".into());
            }
            if parts.get(*pos) == Some(&"times") {
                *pos += 1;
            }
            return Ok((
                Expression::TextRepeat(Box::new(Expression::Single(value)), Box::new(count)),
                Kind::Text,
            ));
        }
        if kind == Kind::Number && parts.get(*pos..=*pos + 3) == Some(&["to", "the", "power", "of"])
        {
            *pos += 4;
            if *pos == parts.len() {
                return Err(
                    "Add a whole-number exponent after 'to the power of', like '2 to the power of 3'."
                        .into(),
                );
            }
            let (exponent, exponent_kind) = parse_part(parts, pos, names, depth + 1)?;
            if exponent_kind != Kind::Number {
                return Err("The power exponent must be a whole number.".into());
            }
            return Ok((
                Expression::Power(Box::new(Expression::Single(value)), Box::new(exponent)),
                Kind::Number,
            ));
        }
        if kind == Kind::Number
            && parts.get(*pos) == Some(&"percent")
            && parts.get(*pos + 1) == Some(&"of")
        {
            *pos += 2;
            if *pos == parts.len() {
                return Err("Add a number after 'percent of', like '15 percent of 200'.".into());
            }
            let (of, of_kind) = parse_part(parts, pos, names, depth + 1)?;
            if of_kind != Kind::Number {
                return Err("Use numbers with 'percent of'.".into());
            }
            return Ok((
                Expression::Percent(Box::new(Expression::Single(value)), Box::new(of)),
                Kind::Number,
            ));
        }
        Ok((Expression::Single(value), kind))
    }
}

fn is_empty_text_literal(expression: &Expression) -> bool {
    matches!(expression, Expression::Single(Term::Literal(Value::Text(text))) if text.is_empty())
}

/// `letter N of text` and `letters N through M of text`.
fn letter_form<'a>(
    parts: &[&'a str],
    pos: &mut usize,
    names: &Names,
    depth: usize,
) -> Result<(Expression<'a>, Kind), String> {
    let word = parts[*pos];
    let example = if word == "letter" {
        "letter 1 of name"
    } else {
        "letters 2 through 4 of name"
    };
    let wrong = || format!("Write '{example}'.");
    *pos += 1;
    let number = |pos: &mut usize| -> Result<Expression<'a>, String> {
        if *pos == parts.len() {
            return Err(wrong());
        }
        let (value, kind) = parse_part(parts, pos, names, depth + 1)?;
        if kind != Kind::Number {
            return Err(format!(
                "Use a whole number for the letter position, like '{example}'."
            ));
        }
        Ok(value)
    };
    let first = number(pos)?;
    let second = if word == "letters" {
        if parts.get(*pos) == Some(&"to") {
            return Err(
                "Write 'through' between the numbers, like 'letters 2 through 4 of name'.".into(),
            );
        }
        if parts.get(*pos) != Some(&"through") {
            return Err(wrong());
        }
        *pos += 1;
        Some(number(pos)?)
    } else {
        None
    };
    if parts.get(*pos) != Some(&"of") {
        return Err(wrong());
    }
    *pos += 1;
    if *pos == parts.len() {
        return Err(wrong());
    }
    let (text, kind) = parse_part(parts, pos, names, depth + 1)?;
    if kind != Kind::Text {
        return Err(format!(
            "'{word}' works on text. Use 'text from' to turn a number into text first."
        ));
    }
    let text = Box::new(text);
    let first = Box::new(first);
    Ok((
        match second {
            Some(last) => Expression::Letters(first, Box::new(last), text),
            None => Expression::Letter(first, text),
        },
        Kind::Text,
    ))
}

fn parse_expr<'a>(
    parts: &[&'a str],
    pos: &mut usize,
    names: &Names,
    depth: usize,
) -> Result<(Expression<'a>, Kind), String> {
    if parts.get(*pos) == Some(&"round") {
        return parse_round(parts, pos, names);
    }
    let (first_expr, first_kind) = parse_part(parts, pos, names, depth)?;
    let mut active_sign: Option<Sign> = None;
    let mut items = vec![first_expr];

    while *pos < parts.len() {
        let word = parts[*pos];
        if word == ")" {
            break;
        }
        let Some(sign) = parse_sign(word)? else {
            return Err("Use +, -, * or 'with' between values.".into());
        };
        if let Some(previous) = active_sign {
            if previous != sign {
                return Err(BRACKET_HELP.into());
            }
        } else {
            active_sign = Some(sign);
        }
        *pos += 1;
        let (next_expr, next_kind) = parse_part(parts, pos, names, depth)?;
        if sign != Sign::With && (first_kind == Kind::BigDecimal || next_kind == Kind::BigDecimal) {
            if first_kind != next_kind {
                return Err("Use two big decimals; Number is not implicitly promoted.".into());
            }
            if sign == Sign::Div {
                return Err("Big decimal division needs explicit precision: divide a by b to 3 decimal places.".into());
            }
        } else if sign != Sign::With && (first_kind != Kind::Number || next_kind != Kind::Number) {
            return Err(
                "Only numbers can be used with +, -, or *. Use 'with' to join text.".into(),
            );
        }
        items.push(next_expr);
    }

    match active_sign {
        None => Ok((items.pop().unwrap(), first_kind)),
        Some(Sign::With) => Ok((Expression::Chain(Sign::With, items), Kind::Text)),
        Some(sign) if first_kind == Kind::BigDecimal => {
            Ok((Expression::BigChain(sign, items), Kind::BigDecimal))
        }
        Some(sign) => Ok((Expression::Chain(sign, items), Kind::Number)),
    }
}

#[inline(never)]
fn parse_round<'a>(
    parts: &[&'a str],
    pos: &mut usize,
    names: &Names,
) -> Result<(Expression<'a>, Kind), String> {
    *pos += 1;
    let inner_start = *pos;
    if let Some(direction) = parts[*pos..]
        .iter()
        .position(|word| *word == "up" || *word == "down")
    {
        let direction = inner_start + direction;
        if parts.get(direction + 1).is_some() {
            return Err("Write 'round 12.567 up' or 'round 12.567 down'.".into());
        }
        let inner = &parts[inner_start..direction];
        if inner.is_empty() {
            return Err("Add a number to round up or down.".into());
        }
        let (rounded, kind) = expression(inner, names)?;
        if kind != Kind::Number {
            return Err("Only numbers can be rounded.".into());
        }
        *pos = direction + 1;
        if parts[direction] == "up" {
            return Ok((Expression::RoundUp(Box::new(rounded)), Kind::Number));
        }
        return Ok((Expression::RoundDown(Box::new(rounded)), Kind::Number));
    }
    let inner_end;
    if parts.get(*pos) == Some(&"(") {
        let open = *pos;
        *pos += 1;
        let mut nested = 1usize;
        let mut close = None;
        while *pos < parts.len() {
            match parts[*pos] {
                "(" => {
                    nested += 1;
                    if nested > 32 {
                        return Err(
                            "Too many brackets inside each other. Use at most 32 levels.".into(),
                        );
                    }
                    *pos += 1;
                }
                ")" => {
                    nested -= 1;
                    if nested == 0 {
                        close = Some(*pos);
                        break;
                    }
                    *pos += 1;
                }
                _ => *pos += 1,
            }
        }
        let close = close.ok_or_else(|| "Close this '(' with ')'.".to_string())?;
        inner_end = close;
        *pos = open + 1;
        let inner = &parts[*pos..inner_end];
        if inner.is_empty() {
            return Err("Brackets need a value inside, like (1 + 2).".into());
        }
        let (rounded, kind) = expression(inner, names)?;
        if kind != Kind::Number {
            return Err("Only numbers can be rounded.".into());
        }
        *pos = close + 1;
        if parts.get(*pos) != Some(&"to") {
            return Err("Write 'round (1 / 3) to 2 places'.".into());
        }
        *pos += 1;
        let places = parts
            .get(*pos)
            .ok_or("Add the number of decimal places, like 'round 1.005 to 2 places'.")?;
        if !places.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err("Use a whole-number place count from 0 to 18.".into());
        }
        let places = places
            .parse::<u32>()
            .map_err(|_| "Use a whole-number place count from 0 to 18.")?;
        if places > u32::from(MAX_SCALE) {
            return Err("Use a whole-number place count from 0 to 18.".into());
        }
        *pos += 1;
        if parts.get(*pos) != Some(&"places") {
            return Err("Write 'places' after the rounding number.".into());
        }
        *pos += 1;
        return Ok((Expression::Round(Box::new(rounded), places), Kind::Number));
    }

    let to = parts[inner_start..]
        .iter()
        .position(|word| *word == "to")
        .map(|offset| inner_start + offset);
    let to = to.ok_or("Write 'to' and a place count, like 'round price to 2 places'.")?;
    let inner = &parts[inner_start..to];
    if inner.is_empty() {
        return Err("Add a number to round, like 'round price to 2 places'.".into());
    }
    let (rounded, kind) = expression(inner, names)?;
    if kind != Kind::Number {
        return Err("Only numbers can be rounded.".into());
    }
    *pos = to + 1;
    let places = parts
        .get(*pos)
        .ok_or("Add the number of decimal places, like 'round 1.005 to 2 places'.")?;
    if !places.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("Use a whole-number place count from 0 to 18.".into());
    }
    let places = places
        .parse::<u32>()
        .map_err(|_| "Use a whole-number place count from 0 to 18.")?;
    if places > u32::from(MAX_SCALE) {
        return Err("Use a whole-number place count from 0 to 18.".into());
    }
    *pos += 1;
    if parts.get(*pos) != Some(&"places") {
        return Err("Write 'places' after the rounding number.".into());
    }
    *pos += 1;
    Ok((Expression::Round(Box::new(rounded), places), Kind::Number))
}

fn expression<'a>(parts: &[&'a str], names: &Names) -> Result<(Expression<'a>, Kind), String> {
    if parts.is_empty() {
        return Err("Expected a value, like 20 or \"Hello\".".into());
    }
    if cfg!(feature = "candidate-tuples") && parts[0] == "tuple" && parts.get(1) == Some(&"of") {
        let items = &parts[2..];
        if items.len() < 3 || items.len().is_multiple_of(2) || items.len() > 15 {
            return Err("Write two to eight tuple values separated by commas.".into());
        }
        let mut shape = tuple::Shape::empty();
        let mut values = Vec::new();
        for (index, item) in items.iter().enumerate() {
            if index % 2 == 1 {
                if *item != "," {
                    return Err("Separate tuple values with commas.".into());
                }
            } else {
                let (value, kind) = term(item, names)?;
                shape.push(kind)?;
                values.push(value);
            }
        }
        return Ok((Expression::TupleMake(values, shape), Kind::Tuple(shape)));
    }
    if parts[0] == "list" && parts.get(1) == Some(&"of") {
        let mut items = Vec::new();
        let mut item_kind = None;
        let mut expect_item = true;
        for &part in &parts[2..] {
            if part == "," {
                if expect_item {
                    return Err("Put one item between each comma in a list.".into());
                }
                expect_item = true;
                continue;
            }
            if !expect_item {
                return Err("Separate list items with commas, like 'list of 1, 2, 3'.".into());
            }
            let (item, kind) = term(part, names)?;
            let found_kind = source_element_kind(kind)
                .ok_or("Lists cannot contain other lists. Use a record to group values.")?;
            if let Some(expected) = item_kind
                && expected != found_kind
            {
                return Err(list_kind_mismatch(expected, found_kind));
            }
            item_kind = Some(found_kind);
            items.push(item);
            if items.len() > ListLimits::default().max_elements {
                return Err(format!(
                    "A list can hold at most {} items.",
                    ListLimits::default().max_elements
                ));
            }
            expect_item = false;
        }
        if items.is_empty() || expect_item {
            return Err("Add at least one item after 'list of'.".into());
        }
        let item_kind = item_kind.unwrap();
        return Ok((Expression::List(items, item_kind), Kind::List(item_kind)));
    }
    if has_boolean_syntax(parts)? {
        return Ok((
            Expression::Boolean(Box::new(parse_condition(parts, names)?)),
            Kind::Boolean,
        ));
    }
    let mut pos = 0;
    let (expr, kind) = parse_expr(parts, &mut pos, names, 0)?;
    if pos != parts.len() {
        return Err(if parts[pos] == ")" {
            "Remove the extra ')' or add '(' before it.".into()
        } else {
            "Use +, -, * or 'with' between values.".into()
        });
    }
    Ok((expr, kind))
}

fn grouped_expression<'a>(
    parts: &[&'a str],
    names: &Names,
    depth: usize,
) -> Result<(Expression<'a>, Kind), String> {
    if has_boolean_syntax(parts)? {
        return Ok((
            Expression::Boolean(Box::new(parse_condition(parts, names)?)),
            Kind::Boolean,
        ));
    }
    let mut pos = 0;
    let (expression, kind) = parse_expr(parts, &mut pos, names, depth)?;
    if pos != parts.len() {
        return Err("Use +, -, * or 'with' between values.".into());
    }
    Ok((expression, kind))
}

struct ParsedTaskCall<'a> {
    name: &'a str,
    arguments: Vec<Expression<'a>>,
    return_kind: Kind,
}

fn task_call<'a>(
    parts: &[&'a str],
    names: &Names<'a>,
    allow_procedure: bool,
) -> Result<Option<ParsedTaskCall<'a>>, String> {
    let Some(&task_name) = parts.first() else {
        return Ok(None);
    };
    let Some(signature) = names.tasks.get(task_name) else {
        return Ok(None);
    };
    if names.procedure_names.contains(task_name) && !allow_procedure {
        return Err(format!(
            "Task '{task_name}' does not return a value. Use 'do {task_name}' to run it."
        ));
    }
    if parts.len() == 1 && signature.parameters.is_empty() {
        return Ok(Some(ParsedTaskCall {
            name: task_name,
            arguments: Vec::new(),
            return_kind: signature.return_kind,
        }));
    }
    if parts.get(1) != Some(&"using") {
        return Err(if allow_procedure {
            format!("Run task procedure '{task_name}' with 'do {task_name} using' and its inputs.")
        } else {
            format!(
                "Call task '{task_name}' with 'using' and its inputs, like 'set result to {task_name} using value'."
            )
        });
    }
    let mut argument_parts = Vec::new();
    let mut start = 2;
    let mut depth = 0usize;
    for index in 2..=parts.len() {
        if index < parts.len() {
            match parts[index] {
                "(" => depth += 1,
                ")" => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        let at_end = index == parts.len();
        if at_end || (parts[index] == "," && depth == 0) {
            if start == index {
                if at_end && argument_parts.is_empty() {
                    break;
                }
                return Err("Put one task input between each comma.".into());
            }
            argument_parts.push(&parts[start..index]);
            start = index + 1;
        }
    }
    if argument_parts.len() != signature.parameters.len() {
        let expected_word = if signature.parameters.len() == 1 {
            "input"
        } else {
            "inputs"
        };
        let found_word = if argument_parts.len() == 1 {
            "input"
        } else {
            "inputs"
        };
        return Err(format!(
            "Task '{task_name}' needs {} {expected_word}, but this call supplies {} {found_word}.",
            signature.parameters.len(),
            argument_parts.len()
        ));
    }
    let mut arguments = Vec::new();
    arguments
        .try_reserve_exact(argument_parts.len())
        .map_err(|_| "Not enough memory to check these task inputs.".to_string())?;
    for (parts, parameter) in argument_parts.iter().zip(&signature.parameters) {
        let (argument, found) = expression(parts, names)?;
        if found != parameter.kind {
            return Err(format!(
                "Input '{}' for task '{}' must be {}, not {}.",
                parameter.name,
                task_name,
                kind_name(parameter.kind),
                kind_name(found)
            ));
        }
        arguments.push(argument);
    }
    Ok(Some(ParsedTaskCall {
        name: task_name,
        arguments,
        return_kind: signature.return_kind,
    }))
}

fn boolean_operators(tokens: &[&str]) -> Result<(bool, bool, bool), String> {
    let mut depth = 0usize;
    let mut has_comparison = false;
    let mut has_and = false;
    let mut has_or = false;
    for token in tokens {
        match *token {
            "(" => {
                depth += 1;
                if depth > 32 {
                    return Err(
                        "Too many brackets inside each other. Use at most 32 levels.".into(),
                    );
                }
            }
            ")" if depth == 0 => {
                return Err("Remove the extra ')' or add '(' before it.".into());
            }
            ")" => depth -= 1,
            "is" if depth == 0 => has_comparison = true,
            "and" if depth == 0 => has_and = true,
            "or" if depth == 0 => has_or = true,
            "not" if depth == 0 => has_comparison = true,
            "contains" | "starts" | "ends" if depth == 0 => has_comparison = true,
            _ => {}
        }
    }
    if depth != 0 {
        return Err("Close this '(' with ')'.".into());
    }
    Ok((has_comparison, has_and, has_or))
}

fn has_boolean_syntax(tokens: &[&str]) -> Result<bool, String> {
    let (has_comparison, has_and, has_or) = boolean_operators(tokens)?;
    Ok(has_comparison
        || has_and
        || has_or
        || tokens
            .iter()
            .any(|word| matches!(*word, "=" | "==" | ">" | "<" | ">=" | "<=" | "!=")))
}

fn parse_comparison<'a>(tokens: &[&'a str], names: &Names) -> Result<Comparison<'a>, String> {
    if tokens.iter().any(|word| matches!(*word, "=" | "==")) {
        return Err("Use 'is' to compare, like 'if age is 18'.".into());
    }
    if tokens
        .iter()
        .any(|word| matches!(*word, ">" | "<" | ">=" | "<=" | "!="))
    {
        return Err(
            "Use words to compare: 'is not', 'is more than', 'is less than', 'is at least' or 'is at most'."
                .into(),
        );
    }
    let mut depth = 0usize;
    let mut operator = None;
    for (index, token) in tokens.iter().enumerate() {
        match *token {
            "(" => depth += 1,
            ")" => depth -= 1,
            "is" if depth == 0 => {
                if operator.is_some() {
                    return Err(
                        "Compare two values in one check. Join checks with 'and' or 'or'.".into(),
                    );
                }
                let (op, width) = match tokens.get(index + 1..) {
                    Some(["not", ..]) => (ComparisonOp::IsNot, 2),
                    Some(["more", "than", ..]) => (ComparisonOp::MoreThan, 3),
                    Some(["less", "than", ..]) => (ComparisonOp::LessThan, 3),
                    Some(["at", "least", ..]) => (ComparisonOp::AtLeast, 3),
                    Some(["at", "most", ..]) => (ComparisonOp::AtMost, 3),
                    _ => (ComparisonOp::Is, 1),
                };
                operator = Some((index, width, op));
            }
            "contains" | "starts" | "ends" if depth == 0 => {
                if operator.is_some() {
                    return Err(
                        "Compare two values in one check. Join checks with 'and' or 'or'.".into(),
                    );
                }
                let op = match *token {
                    "contains" => ComparisonOp::Contains,
                    "starts" if tokens.get(index + 1) == Some(&"with") => ComparisonOp::StartsWith,
                    "ends" if tokens.get(index + 1) == Some(&"with") => ComparisonOp::EndsWith,
                    word => {
                        return Err(format!(
                            "Write '{word} with', like 'if name {word} with \"A\"'."
                        ));
                    }
                };
                let width = if op == ComparisonOp::Contains { 1 } else { 2 };
                operator = Some((index, width, op));
            }
            _ => {}
        }
    }
    let Some((index, width, op)) = operator else {
        if tokens
            .iter()
            .any(|word| matches!(*word, "begins" | "begin"))
        {
            return Err("Write 'starts with', like 'if name starts with \"A\"'.".into());
        }
        if tokens
            .iter()
            .any(|word| matches!(*word, "has" | "includes" | "contain"))
        {
            return Err("Write 'contains', like 'if name contains \"a\"'.".into());
        }
        return Err("Try 'if age is 18' or 'if age is at least 18'.".into());
    };
    let left_tokens = &tokens[..index];
    let right_tokens = &tokens[index + width..];
    if left_tokens.is_empty() {
        return Err("Add a value before 'is', like 'if age is 18'.".into());
    }
    if left_tokens.is_empty()
        && matches!(
            op,
            ComparisonOp::Contains | ComparisonOp::StartsWith | ComparisonOp::EndsWith
        )
    {
        return Err("Add the text to check before the word, like 'if name contains \"a\"'.".into());
    }
    if right_tokens.is_empty() {
        return Err(match op {
            ComparisonOp::Is => "Add a value after 'is', like 'if age is 18'.".into(),
            ComparisonOp::IsNot => "Add a value after 'is not', like 'if age is not 18'.".into(),
            ComparisonOp::MoreThan | ComparisonOp::LessThan => {
                "Add a value after 'is more than' or 'is less than', like 'if age is more than 18'."
                    .into()
            }
            ComparisonOp::AtLeast => {
                "Add a value after 'is at least', like 'if age is at least 18'.".into()
            }
            ComparisonOp::AtMost => {
                "Add a value after 'is at most', like 'if age is at most 18'.".into()
            }
            ComparisonOp::Contains => {
                "Add the text to look for, like 'if name contains \"a\"'.".into()
            }
            ComparisonOp::StartsWith => {
                "Add the text to look for, like 'if name starts with \"A\"'.".into()
            }
            ComparisonOp::EndsWith => {
                "Add the text to look for, like 'if photo ends with \".jpg\"'.".into()
            }
        });
    }
    let (left, left_kind) = expression(left_tokens, names)?;
    let (right, right_kind) = expression(right_tokens, names)?;
    if matches!(
        op,
        ComparisonOp::Contains | ComparisonOp::StartsWith | ComparisonOp::EndsWith
    ) {
        let word = match op {
            ComparisonOp::Contains => "contains",
            ComparisonOp::StartsWith => "starts with",
            _ => "ends with",
        };
        for (side, kind) in [(left_tokens, left_kind), (right_tokens, right_kind)] {
            if kind != Kind::Text {
                return Err(match side {
                    [name] if names.get(name).is_some() => format!(
                        "'{word}' works on text. '{name}' is {}; use 'text from {name}' first.",
                        kind_name_with_article(kind)
                    ),
                    _ => format!(
                        "'{word}' works on text. This value is {}.",
                        kind_name_with_article(kind)
                    ),
                });
            }
        }
        return Ok(Comparison {
            left: Box::new(left),
            op,
            right: Box::new(right),
        });
    }
    if left_kind != right_kind {
        return Err(format!(
            "This check compares {} with {}. Compare values of the same kind.",
            kind_name(left_kind),
            kind_name(right_kind)
        ));
    }
    if left_kind == Kind::Quantity {
        return Err("Read a quantity magnitude and unit explicitly before comparing.".into());
    }
    if matches!(left_kind, Kind::List(_)) {
        return Err("Compare numbers, text or yes/no values. Lists cannot be compared yet.".into());
    }
    if matches!(
        op,
        ComparisonOp::MoreThan
            | ComparisonOp::LessThan
            | ComparisonOp::AtLeast
            | ComparisonOp::AtMost
    ) && !matches!(left_kind, Kind::Number | Kind::BigDecimal)
    {
        return Err(
            "Only numbers can be more or less than each other. Use 'is' or 'is not' for text or yes/no values."
                .into(),
        );
    }
    Ok(Comparison {
        left: Box::new(left),
        op,
        right: Box::new(right),
    })
}

fn parse_condition<'a>(tokens: &[&'a str], names: &Names) -> Result<Condition<'a>, String> {
    let tokens = strip_condition_parentheses(tokens)?;
    if tokens.is_empty() {
        return Err("Add a yes/no value or comparison inside the brackets.".into());
    }
    if let Some(contains) = tokens.iter().position(|word| *word == "contains") {
        let left_tokens = &tokens[..contains];
        let right_tokens = &tokens[contains + 1..];
        if left_tokens.len() == 1
            && let Some(Kind::List(element_kind)) = names.get(left_tokens[0])
        {
            if right_tokens.is_empty() {
                return Err("Add a value after 'contains', like 'if numbers contains 20'.".into());
            }
            let (value, value_kind) = expression(right_tokens, names)?;
            if value_kind != source_kind_for_element(*element_kind) {
                return Err(format!(
                    "This list holds {}, so it cannot check a value with {}.",
                    kind_name(source_kind_for_element(*element_kind)),
                    kind_name(value_kind)
                ));
            }
            return Ok(Condition::In(Box::new(value), left_tokens[0]));
        }
    }
    if let Some(is_index) = tokens.iter().position(|word| *word == "is") {
        let left_tokens = &tokens[..is_index];
        let right_tokens = &tokens[is_index + 1..];

        let checked_kind = match right_tokens {
            ["a", "big", "decimal"] if cfg!(feature = "candidate-big-decimal") => {
                Some(Kind::BigDecimal)
            }
            ["a", "number"] => Some(Kind::Number),
            ["text"] => Some(Kind::Text),
            ["a", "boolean"] | ["boolean"] => Some(Kind::Boolean),
            ["a", "list"] => None,
            ["a", "record"] => Some(Kind::Record),
            _ => {
                if right_tokens.len() == 2 && right_tokens[0] == "a" {
                    return Err(
                        "Choose a known type after 'is a': number, boolean, list or record. For text, write 'is text'."
                            .into(),
                    );
                }
                None
            }
        };
        if checked_kind.is_some() || right_tokens == ["a", "list"] {
            if left_tokens.len() != 1 {
                return Err("Check one value's type at a time, like 'if age is a number'.".into());
            }
            let (operand, actual_kind) = term(left_tokens[0], names)?;
            let matches = match checked_kind {
                Some(expected) => actual_kind == expected,
                None => matches!(actual_kind, Kind::List(_)),
            };
            let name = match operand {
                Term::Name(name) => Some(name),
                Term::Literal(_) => None,
            };
            return Ok(Condition::Static(matches, name));
        }

        if right_tokens.first() == Some(&"not") && right_tokens.get(1) == Some(&"between") {
            let bounds = &right_tokens[2..];
            let Some(and_index) = bounds.iter().position(|word| *word == "and") else {
                return Err(
                    "Write 'is not between 50 and 100', with 'and' between both numbers.".into(),
                );
            };
            let lower = &bounds[..and_index];
            let upper = &bounds[and_index + 1..];
            if left_tokens.is_empty() || lower.is_empty() || upper.is_empty() {
                return Err(
                    "Write 'is not between 50 and 100', with a number on each side of 'and'."
                        .into(),
                );
            }
            let (value, value_kind) = expression(left_tokens, names)?;
            let (lower, lower_kind) = expression(lower, names)?;
            let (upper, upper_kind) = expression(upper, names)?;
            if value_kind != Kind::Number
                || lower_kind != Kind::Number
                || upper_kind != Kind::Number
            {
                return Err("'between' checks numbers only.".into());
            }
            return Ok(Condition::Between(
                Box::new(value),
                Box::new(lower),
                Box::new(upper),
                true,
            ));
        }

        if right_tokens.first() == Some(&"between") {
            let bounds = &right_tokens[1..];
            let Some(and_index) = bounds.iter().position(|word| *word == "and") else {
                return Err(
                    "Write 'is between 50 and 100', with 'and' between both numbers.".into(),
                );
            };
            let lower = &bounds[..and_index];
            let upper = &bounds[and_index + 1..];
            if left_tokens.is_empty() || lower.is_empty() || upper.is_empty() {
                return Err(
                    "Write 'is between 50 and 100', with a number on each side of 'and'.".into(),
                );
            }
            let (value, value_kind) = expression(left_tokens, names)?;
            let (lower, lower_kind) = expression(lower, names)?;
            let (upper, upper_kind) = expression(upper, names)?;
            if value_kind != Kind::Number
                || lower_kind != Kind::Number
                || upper_kind != Kind::Number
            {
                return Err("'between' checks numbers only.".into());
            }
            return Ok(Condition::Between(
                Box::new(value),
                Box::new(lower),
                Box::new(upper),
                false,
            ));
        }

        if right_tokens == ["empty"] {
            let (value, value_kind) = expression(left_tokens, names)?;
            if value_kind != Kind::Text {
                return Err(
                    "'is empty' works on text. Use text with straight double quotes.".into(),
                );
            }
            return Ok(Condition::Empty(Box::new(value), false));
        }

        if right_tokens == ["not", "empty"] {
            let (value, value_kind) = expression(left_tokens, names)?;
            if value_kind != Kind::Text {
                return Err(
                    "'is not empty' works on text. Use text with straight double quotes.".into(),
                );
            }
            return Ok(Condition::Empty(Box::new(value), true));
        }
    }
    if tokens.contains(&"and") && tokens.contains(&"or") {
        return Err(
            "Use either 'and' or 'or' in one 'if'. Put the other choice in an 'if' inside it."
                .into(),
        );
    }
    let (has_comparison, has_and, has_or) = boolean_operators(tokens)?;
    if has_and || has_or {
        let joiner = if has_and { "and" } else { "or" };
        let mut parts = Vec::new();
        let mut start = 0;
        let mut depth = 0usize;
        for (index, token) in tokens.iter().enumerate() {
            match *token {
                "(" => depth += 1,
                ")" => depth -= 1,
                word if depth == 0 && word == joiner => {
                    parts.push(&tokens[start..index]);
                    start = index + 1;
                }
                _ => {}
            }
        }
        parts.push(&tokens[start..]);
        if parts.iter().any(|part| part.is_empty()) {
            return Err(
                "Write the whole check on both sides, like 'age is 13 or age is 14'.".into(),
            );
        }
        let conditions = parts
            .into_iter()
            .map(|part| parse_condition(part, names))
            .collect::<Result<Vec<_>, _>>()?;
        return if has_and {
            Ok(Condition::All(conditions))
        } else {
            Ok(Condition::Any(conditions))
        };
    }
    if tokens[0] == "not" {
        let negations = tokens.iter().take_while(|token| **token == "not").count();
        if negations > 32 {
            return Err("Use at most 32 'not' words in one check.".into());
        }
        if negations == tokens.len() {
            return Err("Add a yes/no value after 'not', like 'not ready'.".into());
        }
        let mut condition = parse_condition(&tokens[negations..], names)?;
        for _ in 0..negations {
            condition = Condition::Not(Box::new(condition));
        }
        return Ok(condition);
    }
    if let Some(is_index) = tokens.iter().position(|word| *word == "is") {
        if tokens.get(is_index + 1..) == Some(&["in"]) {
            return Err(
                "Add a value or field name after 'is in', like 'if \"pear\" is in fruits'.".into(),
            );
        }
        if tokens.get(is_index + 1) == Some(&"in") {
            let left_tokens = &tokens[..is_index];
            let target_tokens = &tokens[is_index + 2..];
            if left_tokens.is_empty() || target_tokens.len() != 1 {
                return Err("Write 'if value is in list' or 'if \"field\" is in record'.".into());
            }
            let (value, value_kind) = expression(left_tokens, names)?;
            let target = target_tokens[0];
            match names.get(target) {
                Some(Kind::Set(element_kind)) if cfg!(feature = "candidate-sets") => {
                    if value_kind != source_kind_for_element(*element_kind) {
                        return Err(
                            "The membership value must match the set's declared scalar kind."
                                .into(),
                        );
                    }
                }
                Some(Kind::List(element_kind)) => {
                    let element_kind = source_kind_for_element(*element_kind);
                    if value_kind != element_kind {
                        return Err(format!(
                            "This list holds {}, so it cannot check a value with {}.",
                            kind_name(element_kind),
                            kind_name(value_kind)
                        ));
                    }
                }
                Some(Kind::Record) => {
                    if value_kind != Kind::Text {
                        return Err(
                            "Record key checks need text field names in double quotes.".into()
                        );
                    }
                }
                _ => {
                    return Err(format!(
                        "'{target}' is not a list or record. Set it with 'list of' or a 'record' block first."
                    ));
                }
            }
            return Ok(Condition::In(Box::new(value), target));
        }
    }
    if has_comparison
        || tokens
            .iter()
            .any(|word| matches!(*word, "=" | "==" | ">" | "<" | ">=" | "<=" | "!="))
    {
        return Ok(Condition::Check(parse_comparison(tokens, names)?));
    }
    if let [value] = tokens {
        if names.get(value).is_none() && is_valid_name(value) {
            return Err(format!(
                "Set '{value}' to yes or no first, or compare it like 'if {value} is 18'."
            ));
        }
        let (term, kind) = term(value, names)?;
        if kind == Kind::Boolean {
            return Ok(Condition::Value(term));
        }
        return Err("Write the whole check on both sides, like 'age is 13 or age is 14'.".into());
    }
    if tokens
        .iter()
        .any(|word| matches!(*word, "begins" | "begin"))
    {
        return Err("Write 'starts with', like 'if name starts with \"A\"'.".into());
    }
    if tokens
        .iter()
        .any(|word| matches!(*word, "has" | "includes" | "contain"))
    {
        return Err("Write 'contains', like 'if name contains \"a\"'.".into());
    }
    Err("Use a yes/no value or a comparison, like 'if age is 18'.".into())
}

fn strip_condition_parentheses<'slice, 'word>(
    mut tokens: &'slice [&'word str],
) -> Result<&'slice [&'word str], String> {
    let mut levels = 0usize;
    loop {
        if tokens.first() != Some(&"(") {
            return Ok(tokens);
        }
        levels += 1;
        if levels > 32 {
            return Err("Too many brackets inside each other. Use at most 32 levels.".into());
        }
        let mut depth = 0usize;
        let mut close = None;
        for (index, token) in tokens.iter().enumerate() {
            match *token {
                "(" => depth += 1,
                ")" => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let close = close.ok_or_else(|| "Close this '(' with ')'.".to_string())?;
        if close != tokens.len() - 1 {
            return Ok(tokens);
        }
        tokens = &tokens[1..close];
    }
}

/// Spots a name typed with spaces, like `set my name to "Sam"`.
fn spaced_name(words: &[&str]) -> Option<String> {
    (words.len() > 1
        && words
            .iter()
            .all(|word| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_lowercase())))
    .then(|| format!("Names can't have spaces. Try '{}'.", words.join("_")))
}

/// Explains common slips from other languages before the general message.
fn near_miss(tokens: &[&str]) -> String {
    let first = tokens[0];
    let lower = first.to_lowercase();
    if lower != first
        && matches!(
            lower.as_str(),
            "set"
                | "show"
                | "ask"
                | "if"
                | "repeat"
                | "try"
                | "fail"
                | "otherwise"
                | "end"
                | "note"
        )
    {
        return format!("Commands are lowercase. Write '{lower}'.");
    }
    match lower.as_str() {
        "else" | "elif" | "elseif" => "Use 'otherwise' in place of 'else'.".into(),
        "endif" => "Write 'end if' as two words.".into(),
        "endrepeat" => "Write 'end repeat' as two words.".into(),
        "print" | "echo" | "say" => "Use 'show' to display something, like show \"Hello\".".into(),
        _ if first.starts_with('#') || first.starts_with("//") => {
            "Write 'note' at the start of a note.".into()
        }
        _ => START_WORDS.into(),
    }
}

fn is_unquoted_phrase(parts: &[&str], names: &Names) -> bool {
    parts.len() > 1
        && !((parts.first() == Some(&"type") && parts.get(1) == Some(&"of"))
            || (parts.first() == Some(&"boolean") && parts.get(1) == Some(&"from")))
        && !matches!(
            parts.first().copied(),
            Some(
                "list"
                    | "length"
                    | "item"
                    | "absolute"
                    | "remainder"
                    | "smaller"
                    | "larger"
                    | "number"
                    | "text"
                    | "uppercase"
                    | "lowercase"
                    | "trimmed"
                    | "split"
                    | "letter"
                    | "letters"
                    | "copy"
                    | "reverse"
                    | "combine"
                    | "sorted"
                    | "unique"
                    | "items"
                    | "position"
                    | "count"
                    | "sum"
                    | "minimum"
                    | "maximum"
                    | "average"
                    | "median"
                    | "spread"
                    | "modes"
                    | "percentile"
            )
        )
        && parts.iter().all(|word| {
            !names.contains_key(word) && word.bytes().all(|byte| byte.is_ascii_alphabetic())
        })
}

fn has_operator(words: &[&str]) -> bool {
    words
        .iter()
        .any(|word| matches!(*word, "+" | "-" | "*" | "/" | "with" | "note" | ","))
}

fn one_edit_or_swap(left: &[u8], right: &[u8]) -> bool {
    if left.len() == right.len() {
        let mut first = None;
        let mut second = None;
        for (index, (left, right)) in left.iter().zip(right).enumerate() {
            if left != right {
                match (first, second) {
                    (None, _) => first = Some(index),
                    (Some(_), None) => second = Some(index),
                    (Some(_), Some(_)) => return false,
                }
            }
        }
        return match (first, second) {
            (Some(_), None) => true,
            (Some(first), Some(second)) => {
                second == first + 1 && left[first] == right[second] && left[second] == right[first]
            }
            _ => false,
        };
    }

    let (longer, shorter) = if left.len() > right.len() {
        (left, right)
    } else {
        (right, left)
    };
    if longer.len() - shorter.len() != 1 {
        return false;
    }
    let mut long_index = 0;
    let mut short_index = 0;
    let mut edits = 0;
    while long_index < longer.len() && short_index < shorter.len() {
        if longer[long_index] == shorter[short_index] {
            long_index += 1;
            short_index += 1;
        } else {
            edits += 1;
            long_index += 1;
            if edits > 1 {
                return false;
            }
        }
    }
    if long_index < longer.len() {
        edits += 1;
    }
    edits == 1
}

fn command_error(word: &str) -> String {
    if word.is_ascii() && word.len() <= 7 {
        let mut normalized = [0; 7];
        for (output, input) in normalized.iter_mut().zip(word.bytes()) {
            *output = input.to_ascii_lowercase();
        }
        let word_bytes = &normalized[..word.len()];
        let mut suggestion = None;
        for command in COMMANDS {
            if word.eq_ignore_ascii_case(command) {
                return format!("Commands are lowercase. Write '{command}'.");
            }
            if one_edit_or_swap(word_bytes, command.as_bytes()) {
                if suggestion.is_some() {
                    return START_WORDS.into();
                }
                suggestion = Some(command);
            }
        }
        if let Some(command) = suggestion {
            return format!("Did you mean '{command}'? Commands are lowercase.");
        }
    }
    START_WORDS.into()
}

fn is_note_line(trimmed: &str) -> bool {
    trimmed == "note"
        || trimmed
            .strip_prefix("note")
            .and_then(|rest| rest.chars().next())
            .is_some_and(char::is_whitespace)
}

/// After two paths join, keep only the names that both paths set to the same
/// kind (and, for records, the fields both paths agree on).
fn keep_names_set_on_both_paths<'a>(
    names: &mut Names<'a>,
    first: &Names<'a>,
    second: &Names<'a>,
) -> Vec<&'a str> {
    let mut introduced = Vec::new();
    for (&name, &kind) in &first.kinds {
        if second.get(name) == Some(&kind) {
            if kind == Kind::Table {
                if let (Some(a), Some(b)) = (
                    first.table_columns.get(name),
                    second.table_columns.get(name),
                ) && a == b
                {
                    if names.insert(name, kind).is_none() {
                        introduced.push(name);
                    }
                    names.table_columns.insert(name, a.clone());
                }
                continue;
            }
            if names.insert(name, kind).is_none() {
                introduced.push(name);
            }
            if kind == Kind::Record
                && let (Some(first_fields), Some(second_fields)) = (
                    first.record_fields.get(name),
                    second.record_fields.get(name),
                )
            {
                let common = first_fields
                    .iter()
                    .filter_map(|(&field, &field_kind)| {
                        (second_fields.get(field) == Some(&field_kind))
                            .then_some((field, field_kind))
                    })
                    .collect();
                names.record_fields.insert(name, common);
            }
        }
    }
    introduced.sort_unstable();
    introduced
}

type StatementParser<'a> =
    fn(&mut Parser<'a>, usize, &[&'a str], &mut Names<'a>, usize) -> Result<Action<'a>, String>;

struct Parser<'a> {
    lines: std::iter::Peekable<std::vec::IntoIter<(usize, Vec<&'a str>)>>,
    line: usize,
    iterating_lists: Vec<&'a str>,
    loop_depth: usize,
    task_return_allowed: bool,
    return_kinds: Vec<(usize, Kind)>,
}

impl<'a> Parser<'a> {
    fn close(&mut self, opener: usize, kind: &str) -> Result<(), String> {
        if let Some((_, words)) = self.lines.peek()
            && words == &["end", kind]
        {
            self.lines.next();
            return Ok(());
        }
        if matches!(kind, "if" | "try")
            && let Some((line, words)) = self.lines.peek()
            && words == &["otherwise"]
        {
            self.line = *line;
            let article = if kind == "if" { "an" } else { "a" };
            return Err(format!(
                "Use 'otherwise' only once in {article} '{kind}'; close the block with 'end {kind}'."
            ));
        }
        self.line = opener;
        Err(format!(
            "Close this '{kind}' with 'end {kind}' on its own line."
        ))
    }

    fn record_body(
        &mut self,
        names: &Names<'a>,
        opener: usize,
    ) -> Result<Vec<RecordEntry<'a>>, String> {
        let mut entries = Vec::new();
        let mut field_kinds = HashMap::new();
        loop {
            if let Some(line) = self
                .lines
                .peek()
                .and_then(|(line, tokens)| (tokens == &["end", "record"]).then_some(*line))
            {
                self.lines.next();
                if entries.is_empty() {
                    self.line = line;
                    return Err("Add at least one field to this record.".into());
                }
                return Ok(entries);
            }
            if let Some(line) = self
                .lines
                .peek()
                .and_then(|(line, tokens)| (tokens.first() == Some(&"end")).then_some(*line))
            {
                self.line = line;
                return Err("Close this record with 'end record' on its own line.".into());
            }
            if self.lines.peek().is_none() {
                break;
            }
            let (line, tokens) = self.lines.next().unwrap();
            self.line = line;
            let Some((field_token, value_tokens)) = tokens.split_first() else {
                return Err("Write a field like 'name: \"Maya\"'.".into());
            };
            let Some(field) = field_token.strip_suffix(':') else {
                return Err("Write a field like 'name: \"Maya\"'.".into());
            };
            if !is_valid_name(field) {
                return Err(
                    "Use a lowercase field name like 'unit_price' before the colon.".into(),
                );
            }
            if field.len() > RecordLimits::default().max_field_name_bytes {
                return Err(format!(
                    "A record field name can use at most {} letters.",
                    RecordLimits::default().max_field_name_bytes
                ));
            }
            if value_tokens.is_empty() {
                return Err(format!("Add a value after '{field}:'."));
            }
            if field_kinds.contains_key(field) {
                return Err(format!("The field '{field}' appears more than once."));
            }
            let (expression, kind) = expression(value_tokens, names)?;
            if !matches!(kind, Kind::Text | Kind::Number | Kind::Boolean) {
                return Err(
                    "Record fields can hold text, numbers or yes/no values for now.".into(),
                );
            }
            field_kinds.insert(field, kind);
            entries.push(RecordEntry {
                name: field,
                expression,
                kind,
            });
            if entries.len() > RecordLimits::default().max_fields {
                return Err(format!(
                    "A record can hold at most {} fields.",
                    RecordLimits::default().max_fields
                ));
            }
        }
        self.line = opener;
        Err("Close this 'record' with 'end record' on its own line.".into())
    }

    fn reject_iteration_mutation(&self, name: &str) -> Result<(), String> {
        if self.iterating_lists.contains(&name) {
            Err(format!(
                "Do not change '{name}' while looping through it. Use a different list inside this loop."
            ))
        } else {
            Ok(())
        }
    }

    fn reject_iteration_replacement(&self, name: &str) -> Result<(), String> {
        if self.iterating_lists.contains(&name) {
            Err(format!(
                "Do not replace '{name}' while looping through it. Use a different list inside this loop."
            ))
        } else {
            Ok(())
        }
    }

    fn reject_active_list_arguments(&self, arguments: &[Expression<'a>]) -> Result<(), String> {
        for argument in arguments {
            if let Expression::Single(Term::Name(name)) = argument
                && self.iterating_lists.contains(name)
            {
                return Err(format!(
                    "Do not pass '{name}' to a task or procedure while looping through it. Use a different list inside this loop."
                ));
            }
        }
        Ok(())
    }

    fn reject_constant(&self, names: &Names, name: &str) -> Result<(), String> {
        if names.is_constant(name) {
            Err(format!(
                "'{name}' is a constant and cannot be changed. Keep a separate mutable name with 'set'."
            ))
        } else {
            Ok(())
        }
    }

    fn parse_if_chain(
        &mut self,
        _opener: usize,
        condition: Condition<'a>,
        names: &mut Names<'a>,
        depth: usize,
    ) -> Result<Action<'a>, String> {
        let mut yes_names = names.clone();
        let yes = self.block(&mut yes_names, depth + 1)?;
        let mut no_names = names.clone();
        let no = self.parse_otherwise(names, &mut no_names, depth)?;
        let joined = keep_names_set_on_both_paths(names, &yes_names, &no_names);
        Ok(Action::If(condition, yes, no, joined))
    }

    // The yes-body descent must not reserve stack space for the alternate branch.
    #[inline(never)]
    fn parse_otherwise(
        &mut self,
        names: &Names<'a>,
        no_names: &mut Names<'a>,
        depth: usize,
    ) -> Result<Program<'a>, String> {
        Ok(if let Some((otherwise_line, words)) = self.lines.peek() {
            let otherwise_line = *otherwise_line;
            let words = words.clone();
            if words.first() == Some(&"otherwise") {
                self.lines.next();
                if words.len() >= 2 && words[0] == "otherwise" && words[1] == "if" {
                    let cond_tokens = &words[2..];
                    let nested_condition = parse_condition(cond_tokens, names)?;
                    let nested =
                        self.parse_if_chain(otherwise_line, nested_condition, no_names, depth + 1)?;
                    Program {
                        steps: vec![Step {
                            line: otherwise_line,
                            action: nested,
                        }],
                        tasks: Vec::new(),
                        procedures: Vec::new(),
                    }
                } else if words.as_slice() == ["otherwise"] {
                    self.block(no_names, depth + 1)?
                } else {
                    self.line = otherwise_line;
                    return Err(
                        "Write 'otherwise if <check>' for another choice, or 'otherwise' for the final choice."
                            .into(),
                    );
                }
            } else {
                Program {
                    steps: Vec::new(),
                    tasks: Vec::new(),
                    procedures: Vec::new(),
                }
            }
        } else {
            Program {
                steps: Vec::new(),
                tasks: Vec::new(),
                procedures: Vec::new(),
            }
        })
    }

    // Recursive blocks dispatch only through a small statement-specific frame.
    // Large unrelated commands never occupy every level of a nested block.
    #[inline(never)]
    fn parse_if_action(
        &mut self,
        line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        depth: usize,
    ) -> Result<Action<'a>, String> {
        let action = match tokens {
            ["if"] => {
                return Err("Start a choice with 'if age is 18'.".into());
            }
            ["if", _, "is"] => {
                return Err("Add a value after 'is', like 'if age is 18'.".into());
            }
            ["if", cond_tokens @ ..] => {
                let cond = parse_condition(cond_tokens, names)?;
                let action = self.parse_if_chain(line, cond, names, depth)?;
                self.close(line, "if")?;
                action
            }
            _ => unreachable!("statement dispatcher"),
        };
        Ok(action)
    }

    #[inline(never)]
    fn parse_try_action(
        &mut self,
        line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        depth: usize,
    ) -> Result<Action<'a>, String> {
        let action = match tokens {
            ["try"] => {
                // Approved on 2026-12-26 (question 11). Both blocks start
                // from the names known before 'try': the 'try' steps may
                // stop at any line, so the 'otherwise' steps cannot rely
                // on anything the 'try' steps set.
                let mut try_names = names.clone();
                let body = self.block(&mut try_names, depth + 1)?;
                let Some(&(handler_line, _)) = self
                    .lines
                    .peek()
                    .filter(|(_, words)| words == &["otherwise"])
                else {
                    self.line = line;
                    return Err("Add 'otherwise' and the steps to run if a step fails, then close with 'end try'. A 'try' without 'otherwise' would hide failures.".into());
                };
                if body.steps.is_empty() {
                    self.line = line;
                    return Err("Put the steps to try between 'try' and 'otherwise'.".into());
                }
                self.lines.next();
                let mut handler_names = names.clone();
                let handler = self.block(&mut handler_names, depth + 1)?;
                if handler.steps.is_empty() {
                    self.line = handler_line;
                    return Err("Add at least one step after 'otherwise', like 'show \"That did not work.\"', so a failure is never silent.".into());
                }
                self.close(line, "try")?;
                let joined = keep_names_set_on_both_paths(names, &try_names, &handler_names);
                Action::Try(body, handler, joined)
            }
            ["try", ..] => {
                return Err("Write 'try' on its own line, with the steps to try under it.".into());
            }
            _ => unreachable!("statement dispatcher"),
        };
        Ok(action)
    }

    #[inline(never)]
    fn parse_range_action(
        &mut self,
        line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        depth: usize,
    ) -> Result<Action<'a>, String> {
        let action = match tokens {
            ["count", "from", parts @ ..] => {
                let direction_words =
                    if let Some(down) = parts.iter().position(|word| *word == "down") {
                        let after_down = &parts[down + 1..];
                        let Some(to) = after_down.iter().position(|word| *word == "to") else {
                            return Err("Write 'count from 5 down to 1 as number'.".into());
                        };
                        (
                            RangeDirection::Descending,
                            &parts[..down],
                            &after_down[to + 1..],
                        )
                    } else {
                        let Some(to) = parts.iter().position(|word| *word == "to") else {
                            return Err("Write 'count from 1 to 10 as number'.".into());
                        };
                        (RangeDirection::Ascending, &parts[..to], &parts[to + 1..])
                    };
                let (mut direction, start_parts, tail) = direction_words;
                if start_parts.is_empty() || tail.is_empty() {
                    return Err("Add a start and end number to this count.".into());
                }

                let Some(as_index) = tail.iter().position(|word| *word == "as") else {
                    return Err("Add 'as' and a name, like 'count from 1 to 10 as number'.".into());
                };
                if as_index + 1 != tail.len() - 1 {
                    return Err("Write 'count from 1 to 10 as number'.".into());
                }
                let item_name = tail[as_index + 1];
                if names.contains_key(item_name) {
                    return Err(format!(
                        "Choose a new name for this count item; '{item_name}' is already in use."
                    ));
                }
                let end_and_step = &tail[..as_index];
                let (end_parts, step) =
                    if let Some(by) = end_and_step.iter().position(|word| *word == "by") {
                        (&end_and_step[..by], Some(&end_and_step[by + 1..]))
                    } else {
                        (end_and_step, None)
                    };
                if end_parts.is_empty() {
                    return Err("Add an end number after 'to'.".into());
                }

                let (start, start_kind) = expression(start_parts, names)?;
                let (end, end_kind) = expression(end_parts, names)?;
                if start_kind != Kind::Number || end_kind != Kind::Number {
                    return Err("Count starts and ends must be numbers.".into());
                }
                if matches!(direction, RangeDirection::Ascending)
                    && let (
                        Expression::Single(Term::Literal(Value::Number(start))),
                        Expression::Single(Term::Literal(Value::Number(end))),
                    ) = (&start, &end)
                    && start > end
                {
                    direction = RangeDirection::Descending;
                }
                let step = if let Some(step_parts) = step {
                    if step_parts.is_empty() {
                        return Err("Add a positive whole-number step after 'by'.".into());
                    }
                    let (step, step_kind) = expression(step_parts, names)?;
                    if step_kind != Kind::Number {
                        return Err("The count step must be a whole number.".into());
                    }
                    step
                } else {
                    Expression::Single(Term::Literal(Value::Number(
                        Decimal::parse("1").expect("1 is valid decimal syntax"),
                    )))
                };
                if let Expression::Single(Term::Literal(Value::Number(number))) = &start
                    && !number.is_whole()
                {
                    return Err("The count start must be a whole number.".into());
                }
                if let Expression::Single(Term::Literal(Value::Number(number))) = &end
                    && !number.is_whole()
                {
                    return Err("The count end must be a whole number.".into());
                }
                let mut range_names = names.clone();
                define(&mut range_names, item_name, Kind::Number)?;
                self.loop_depth += 1;
                let body_result = self.block(&mut range_names, depth + 1);
                self.loop_depth -= 1;
                let body = body_result?;
                self.close(line, "count")?;
                Action::Range(item_name, start, end, step, direction, body)
            }
            ["repeat", "each", item_name, "from", parts @ ..] => {
                if names.contains_key(item_name) {
                    return Err(format!(
                        "Choose a new name for this range item; '{item_name}' is already in use."
                    ));
                }
                let (direction, split) =
                    if let Some(down) = parts.iter().position(|word| *word == "down") {
                        let after_down = &parts[down + 1..];
                        let Some(to) = after_down.iter().position(|word| *word == "to") else {
                            return Err("Write 'repeat each day from 5 down to 1'.".into());
                        };
                        let start = &parts[..down];
                        let end_and_step = &after_down[to + 1..];
                        (RangeDirection::Descending, (start, end_and_step))
                    } else {
                        let Some(to) = parts.iter().position(|word| *word == "to") else {
                            return Err("Write 'repeat each day from 1 to 5'.".into());
                        };
                        (RangeDirection::Ascending, (&parts[..to], &parts[to + 1..]))
                    };
                let (start_parts, end_and_step) = split;
                if start_parts.is_empty() || end_and_step.is_empty() {
                    return Err("Add a start and end number to this range.".into());
                }
                let (end_parts, step_parts) =
                    if let Some(by) = end_and_step.iter().position(|word| *word == "by") {
                        (&end_and_step[..by], Some(&end_and_step[by + 1..]))
                    } else {
                        (end_and_step, None)
                    };
                if end_parts.is_empty() {
                    return Err("Add an end number after 'to'.".into());
                }
                let (start, start_kind) = expression(start_parts, names)?;
                let (end, end_kind) = expression(end_parts, names)?;
                if start_kind != Kind::Number || end_kind != Kind::Number {
                    return Err("Range starts and ends must be numbers.".into());
                }
                let step = if let Some(step_parts) = step_parts {
                    if step_parts.is_empty() {
                        return Err("Add a positive whole-number step after 'by'.".into());
                    }
                    let (step, step_kind) = expression(step_parts, names)?;
                    if step_kind != Kind::Number {
                        return Err("The range step must be a whole number.".into());
                    }
                    step
                } else {
                    Expression::Single(Term::Literal(Value::Number(
                        Decimal::parse("1").expect("1 is valid decimal syntax"),
                    )))
                };
                if let Expression::Single(Term::Literal(Value::Number(number))) = &start
                    && !number.is_whole()
                {
                    return Err("The range start must be a whole number.".into());
                }
                if let Expression::Single(Term::Literal(Value::Number(number))) = &end
                    && !number.is_whole()
                {
                    return Err("The range end must be a whole number.".into());
                }
                let mut range_names = names.clone();
                define(&mut range_names, item_name, Kind::Number)?;
                self.loop_depth += 1;
                let body_result = self.block(&mut range_names, depth + 1);
                self.loop_depth -= 1;
                let body = body_result?;
                self.close(line, "repeat")?;
                Action::Range(item_name, start, end, step, direction, body)
            }
            _ => unreachable!("statement dispatcher"),
        };
        Ok(action)
    }

    #[inline(never)]
    fn parse_counted_repeat_action(
        &mut self,
        line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        depth: usize,
    ) -> Result<Action<'a>, String> {
        let parts = &tokens[1..];
        if parts.len() == 1 {
            return Err("Add a whole-number count before 'times', like 'repeat 3 times'.".into());
        }
        let (times, kind) = expression(&parts[..parts.len() - 1], names)?;
        if kind != Kind::Number {
            return Err("Use a whole number, like 'repeat 3 times'.".into());
        }
        if let Expression::Single(Term::Literal(Value::Number(number))) = &times
            && !number.is_whole()
        {
            return Err("Use a whole number, like 'repeat 3 times'.".into());
        }
        // A loop can run zero times.
        self.loop_depth += 1;
        let body_result = self.block(&mut names.clone(), depth + 1);
        self.loop_depth -= 1;
        let body = body_result?;
        self.close(line, "repeat")?;
        Ok(Action::Repeat(times, body))
    }

    #[inline(never)]
    fn parse_repeat_action(
        &mut self,
        line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        depth: usize,
    ) -> Result<Action<'a>, String> {
        let action = match tokens {
            ["repeat", "while", cond_tokens @ ..] => {
                let condition = parse_condition(cond_tokens, names)?;
                self.loop_depth += 1;
                let body_result = self.block(&mut names.clone(), depth + 1);
                self.loop_depth -= 1;
                let body = body_result?;
                self.close(line, "repeat")?;
                Action::RepeatWhile(condition, body)
            }
            ["repeat", "until", cond_tokens @ ..] => {
                let condition = parse_condition(cond_tokens, names)?;
                self.loop_depth += 1;
                let body_result = self.block(&mut names.clone(), depth + 1);
                self.loop_depth -= 1;
                let body = body_result?;
                self.close(line, "repeat")?;
                Action::RepeatUntil(condition, body)
            }
            ["repeat"] => {
                return Err("Add a whole-number count and 'times', like 'repeat 3 times'.".into());
            }
            ["repeat", "times"] => {
                return Err(
                    "Add a whole-number count before 'times', like 'repeat 3 times'.".into(),
                );
            }
            ["repeat", _] => {
                return Err("Add 'times' after the count, like 'repeat 3 times'.".into());
            }
            ["repeat", ..] => return Err("Try 'repeat 3 times'.".into()),
            _ => unreachable!("statement dispatcher"),
        };
        Ok(action)
    }

    #[inline(never)]
    fn parse_for_action(
        &mut self,
        line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        depth: usize,
    ) -> Result<Action<'a>, String> {
        let action = match tokens {
            ["for", "each", item_name, "in", list_name] => {
                if names.contains_key(item_name) {
                    return Err(format!(
                        "Choose a new name for this loop item; '{item_name}' is already in use."
                    ));
                }
                let item_kind = match names.get(list_name) {
                    Some(Kind::Fixed(kind @ (FixedKind::Numbers | FixedKind::Text)))
                        if FIXED_CANDIDATE =>
                    {
                        kind.scalar()
                    }
                    _ => source_kind_for_element(list_kind(list_name, names)?),
                };
                let mut loop_names = names.clone();
                define(&mut loop_names, item_name, item_kind)?;
                self.iterating_lists.push(list_name);
                self.loop_depth += 1;
                let body_result = self.block(&mut loop_names, depth + 1);
                self.loop_depth -= 1;
                self.iterating_lists.pop();
                let body = body_result?;
                self.close(line, "for")?;
                Action::ForEach(item_name, list_name, body)
            }
            ["for", "each", ..] => {
                return Err(
                    "Write 'for each fruit in fruits', then close it with 'end for'.".into(),
                );
            }
            ["for", ..] => {
                return Err(
                    "Write 'for each fruit in fruits', then close it with 'end for'.".into(),
                );
            }
            _ => unreachable!("statement dispatcher"),
        };
        Ok(action)
    }

    #[inline(never)]
    fn parse_set_action(
        &mut self,
        _line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        _depth: usize,
    ) -> Result<Action<'a>, String> {
        match tokens {
            ["set", name, "to", "an", "empty", "set", "of", kind] => {
                let kind = match *kind {
                    "text" => ElementKind::Text,
                    "number" => ElementKind::Decimal,
                    "boolean" => ElementKind::Boolean,
                    _ => return Err("Choose text, number or boolean for a set.".into()),
                };
                if names.contains_key(name) {
                    return Err("Choose a fresh name for this set.".into());
                }
                define(names, name, Kind::Set(kind))?;
                Ok(Action::SetCreate(name, kind))
            }
            ["add", parts @ .., "to", name] | ["remove", parts @ .., "from", name] => {
                self.reject_constant(names, name)?;
                let Some(Kind::Set(kind)) = names.get(name) else {
                    return Err("Expected a typed set.".into());
                };
                let (value, actual) = expression(parts, names)?;
                if actual != source_kind_for_element(*kind) {
                    return Err("The value must match the set's declared scalar kind.".into());
                }
                if tokens[0] == "add" {
                    Ok(Action::SetAdd(name, Box::new(value)))
                } else {
                    Ok(Action::SetRemove(name, Box::new(value)))
                }
            }
            ["show", name] => Ok(Action::Show(Expression::SetDisplay(name))),
            _ => Err(
                "Use 'add value to set_name', 'remove value from set_name' or 'show set_name'."
                    .into(),
            ),
        }
    }

    #[inline(never)]
    fn parse_tuple_unpack(
        &mut self,
        _line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        _depth: usize,
    ) -> Result<Action<'a>, String> {
        let ["set", parts @ .., "from", source] = tokens else {
            return Err("Write 'set width, height from dimensions'.".into());
        };
        let Some(Kind::Tuple(shape)) = names.get(source) else {
            return Err("Unpack values from a tuple.".into());
        };
        if parts.len() != shape.len() * 2 - 1 {
            return Err("Use exactly one target per tuple position.".into());
        }
        let mut targets = Vec::new();
        for (index, word) in parts.iter().enumerate() {
            if index % 2 == 1 {
                if *word != "," {
                    return Err("Separate tuple targets with commas.".into());
                }
            } else {
                if targets.contains(word) {
                    return Err("Each tuple target must be distinct.".into());
                }
                self.reject_constant(names, word)?;
                if names.get(word).copied() != shape.at(index / 2 + 1) {
                    return Err("Each tuple target must already exist and match its position's scalar kind.".into());
                }
                targets.push(*word);
            }
        }
        Ok(Action::TupleUnpack(source, targets))
    }

    #[inline(never)]
    fn parse_matrix_operation(
        &mut self,
        _line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        _depth: usize,
    ) -> Result<Action<'a>, String> {
        use fixed::MatrixOperation;
        let matrix = |name: &str, names: &Names<'_>| {
            if names.get(name) != Some(&Kind::Fixed(FixedKind::Matrix)) {
                return Err("Matrix arithmetic requires a declared numeric matrix.".to_string());
            }
            Ok(())
        };
        let (target, operation) = match tokens {
            ["set", target, "to", "transpose", "of", name] => {
                matrix(name, names)?;
                (*target, MatrixOperation::Transpose(name))
            }
            [
                "set",
                target,
                "to",
                name,
                "matrix",
                "added",
                "to",
                other,
                "matrix",
            ] => {
                matrix(name, names)?;
                matrix(other, names)?;
                (*target, MatrixOperation::Add(name, other))
            }
            ["set", target, "to", name, "matrix", "scaled", "by", scalar] => {
                matrix(name, names)?;
                (
                    *target,
                    MatrixOperation::Scale(name, fixed_number(scalar, names)?),
                )
            }
            [
                "set",
                target,
                "to",
                name,
                "matrix",
                "multiplied",
                "by",
                other,
                "matrix",
            ] => {
                matrix(name, names)?;
                matrix(other, names)?;
                (*target, MatrixOperation::Multiply(name, other))
            }
            _ => return Err("Use an approved matrix arithmetic statement.".into()),
        };
        if names.contains_key(target) {
            return Err("Use a fresh name for the matrix result.".into());
        }
        define(names, target, Kind::Fixed(FixedKind::Matrix))?;
        Ok(Action::Set(
            target,
            Expression::MatrixOperation(Box::new(operation)),
        ))
    }

    #[inline(never)]
    fn parse_table_action(
        &mut self,
        line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        _depth: usize,
    ) -> Result<Action<'a>, String> {
        use crate::table_prototype as model;
        match tokens {
            ["set", name, "to", "table"] => {
                if names.contains_key(name) {
                    return Err("Choose a fresh name for this table.".into());
                }
                let mut schema = Vec::new();
                let mut bytes = 0usize;
                loop {
                    let Some((column_line, words)) = self.lines.next() else {
                        self.line = line;
                        return Err("Close this table with 'end table'.".into());
                    };
                    self.line = column_line;
                    if words == ["end", "table"] { break; }
                    let ["column", column, "as", kind] = words.as_slice() else {
                        return Err("Write 'column item as text', or close the table with 'end table'.".into());
                    };
                    if !is_valid_name(column) {
                        return Err("Use a lowercase snake_case column name.".into());
                    }
                    if schema.iter().any(|(name, _)| name == column) {
                        return Err("Table column names must be unique.".into());
                    }
                    if schema.len() >= model::MAX_TABLE_COLUMNS {
                        return Err("The table reached its column limit.".into());
                    }
                    bytes = bytes.checked_add(column.len()).filter(|&n| n <= model::MAX_TABLE_BYTES)
                        .ok_or_else(|| "The table reached its schema byte limit.".to_string())?;
                    let kind = match *kind {
                        "text" => Kind::Text,
                        "number" => Kind::Number,
                        "boolean" => Kind::Boolean,
                        _ => return Err("Choose text, number or boolean for a table column.".into()),
                    };
                    schema.push((*column, kind));
                }
                if schema.is_empty() {
                    return Err("Add at least one column to this table.".into());
                }
                define(names, name, Kind::Table)?;
                names.table_columns.insert(name, schema.clone());
                Ok(Action::TableCreate(name, schema))
            }
            ["add", "row", parts @ .., "to", name] => {
                let schema = table_schema(names, name)?;
                let mut expressions = Vec::new();
                let mut start = 0;
                let mut depth = 0usize;
                for end in 0..=parts.len() {
                    if end < parts.len() {
                        match parts[end] {
                            "(" => depth += 1,
                            ")" => depth = depth.saturating_sub(1),
                            _ => {}
                        }
                    }
                    if end == parts.len() || (parts[end] == "," && depth == 0) {
                        if start == end || expressions.len() >= schema.len() {
                            return Err(format!(
                                "Table '{}' needs exactly {} row values, one for each column, separated by commas.",
                                table_diagnostic_name(name),
                                schema.len()
                            ));
                        }
                        let (value, kind) = expression(&parts[start..end], names)?;
                        let (column, expected) = schema[expressions.len()];
                        if kind != expected {
                            return Err(format!("Table '{}': {}", table_diagnostic_name(name), table::wrong_cell_kind(column, expected, kind)));
                        }
                        expressions.push(value);
                        start = end + 1;
                    }
                }
                if expressions.len() != schema.len() {
                    return Err(format!(
                        "Table '{}' needs exactly {} row values, one for each column; got {}.",
                        table_diagnostic_name(name),
                        schema.len(),
                        expressions.len()
                    ));
                }
                Ok(Action::TableAdd(name, expressions))
            }
            ["set", "cell", column, "of", "row", row, "of", name, "to", parts @ ..] => {
                let kind = table_column(names, name, column)?;
                let row = table_row_number(row, names, name)?;
                let (value, actual) = expression(parts, names)?;
                if actual != kind {
                    return Err(format!("Table '{}': {}", table_diagnostic_name(name), table::wrong_cell_kind(column, kind, actual)));
                }
                Ok(Action::TableUpdate(name, column, Box::new((row, value))))
            }
            ["remove", "row", row, "from", name] => {
                table_schema(names, name)?;
                Ok(Action::TableRemove(name, table_row_number(row, names, name)?))
            }
            _ => Err("Use 'add row ... to table_name', 'set cell ... of row ... of table_name to ...' or 'remove row ... from table_name'.".into()),
        }
    }

    #[inline(never)]
    fn parse_dictionary_action(
        &mut self,
        _line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        _depth: usize,
    ) -> Result<Action<'a>, String> {
        let kind_of = |name: &str, names: &Names<'_>| match names.get(name) {
            Some(Kind::Dictionary(kind)) => Ok(*kind),
            _ => Err("Expected a typed dictionary.".to_string()),
        };
        let key_term = |key: &'a str, names: &Names<'a>| {
            let (key, kind) = term(key, names)?;
            if kind != Kind::Text {
                return Err("A dictionary key must be text.".to_string());
            }
            Ok(key)
        };
        match tokens {
            ["set", name, "to", "an", "empty", "dictionary", "of", kind] => {
                let kind = match *kind {
                    "text" => ElementKind::Text,
                    "number" => ElementKind::Decimal,
                    "boolean" => ElementKind::Boolean,
                    _ => return Err("Choose text, number or boolean for a dictionary.".into()),
                };
                if names.contains_key(name) {
                    return Err("Choose a fresh name for this dictionary.".into());
                }
                define(names, name, Kind::Dictionary(kind))?;
                Ok(Action::DictionaryCreate(name, kind))
            }
            ["set", "key", key, "of", name, "to", parts @ ..] => {
                let kind = kind_of(name, names)?;
                let key = key_term(key, names)?;
                let (expression, actual) = expression(parts, names)?;
                if actual != source_kind_for_element(kind) {
                    return Err(
                        "The value must match the dictionary's declared scalar kind.".into(),
                    );
                }
                Ok(Action::DictionarySet(name, key, Box::new(expression)))
            }
            ["set", target, "to", "value", "of", "key", key, "in", name] => {
                let kind = kind_of(name, names)?;
                let key = key_term(key, names)?;
                self.reject_constant(names, target)?;
                self.reject_iteration_replacement(target)?;
                define(names, target, source_kind_for_element(kind))?;
                Ok(Action::DictionaryGet(target, name, key))
            }
            ["remove", "key", key, "from", name] => {
                kind_of(name, names)?;
                Ok(Action::DictionaryRemove(name, key_term(key, names)?))
            }
            ["set", target, "to", "keys", "of", name] => {
                kind_of(name, names)?;
                self.reject_constant(names, target)?;
                self.reject_iteration_replacement(target)?;
                define(names, target, Kind::List(ElementKind::Text))?;
                Ok(Action::DictionaryKeys(target, name))
            }
            ["set", target, "to", "number", "of", "keys", "in", name] => {
                kind_of(name, names)?;
                self.reject_constant(names, target)?;
                self.reject_iteration_replacement(target)?;
                define(names, target, Kind::Number)?;
                Ok(Action::DictionaryCount(target, name))
            }
            _ => Err("Use set key, remove key or set a scalar to value of key.".into()),
        }
    }

    #[inline(never)]
    fn parse_queue_action(
        &mut self,
        _line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        _depth: usize,
    ) -> Result<Action<'a>, String> {
        use crate::queue_prototype as model;
        let queue_shape = |name: &str, names: &Names<'_>| match names.get(name) {
            Some(Kind::Queue(shape)) => Ok(*shape),
            _ => Err(format!("'{name}' is not a queue.")),
        };
        match tokens {
            ["set", name, "to", "an", "empty", "queue", "of", kind]
            | [
                "set",
                name,
                "to",
                "an",
                "empty",
                "priority",
                "queue",
                "of",
                kind,
            ] => {
                let mode = if tokens[5] == "priority" {
                    model::Mode::Priority
                } else {
                    model::Mode::Fifo
                };
                let element = match *kind {
                    "text" => model::Kind::Text,
                    "number" => model::Kind::Number,
                    "boolean" => model::Kind::Boolean,
                    _ => return Err("Choose text, number or boolean for a queue.".into()),
                };
                if names.contains_key(name) {
                    return Err("Choose a fresh name for this queue.".into());
                }
                let shape = queue::Shape { mode, element };
                define(names, name, Kind::Queue(shape))?;
                Ok(Action::QueueCreate(name, shape))
            }
            ["enqueue", value, "into", name]
            | ["enqueue", value, "into", name, "with", "priority", _] => {
                let shape = queue_shape(name, names)?;
                let (value, kind) = term(value, names)?;
                if kind != shape.scalar() {
                    return Err("The queued value must match the declared scalar kind.".into());
                }
                let priority = match tokens.get(6) {
                    Some(word) => {
                        let (term, kind) = term(word, names)?;
                        if kind != Kind::Number {
                            return Err("Queue priority must be a number.".into());
                        }
                        Some(term)
                    }
                    None => None,
                };
                if priority.is_some() != (shape.mode == model::Mode::Priority) {
                    return Err(
                        "Use a priority only with a priority queue; FIFO queues have no priority."
                            .into(),
                    );
                }
                Ok(Action::QueueEnqueue(name, value, priority))
            }
            ["set", target, "to", "dequeue", "from", name] => {
                let shape = queue_shape(name, names)?;
                if names.contains_key(target) {
                    return Err("Dequeue into a fresh scalar name.".into());
                }
                define(names, target, shape.scalar())?;
                Ok(Action::QueueDequeue(target, name))
            }
            _ => {
                Err("Use 'enqueue value into queue' or 'set result to dequeue from queue'.".into())
            }
        }
    }

    #[inline(never)]
    fn parse_library_action(
        &mut self,
        _line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        _depth: usize,
    ) -> Result<Action<'a>, String> {
        if !cfg!(feature = "candidate-library") {
            return Err("This build has opted out of the pure library.".into());
        }
        let (target, function, rest) = match tokens {
            ["set", name, "to", "library", function, "using", rest @ ..] => {
                (Some(*name), *function, rest)
            }
            ["show", "library", function, "using", rest @ ..] => (None, *function, rest),
            _ => return Err("Write 'set result to library text.length using value'.".into()),
        };
        let (parameters, result) = library::signature(function).ok_or_else(|| {
            format!(
                "Unknown pure library function '{function}' (catalog {}).",
                library::VERSION
            )
        })?;
        if rest.len() != parameters.len().saturating_mul(2).saturating_sub(1) {
            return Err(format!(
                "'{function}' needs exactly {} comma-separated values.",
                parameters.len()
            ));
        }
        let mut args = Vec::new();
        for (index, expected) in parameters.iter().enumerate() {
            if index > 0 && rest[index * 2 - 1] != "," {
                return Err("Separate library inputs with commas.".into());
            }
            let word = rest[index * 2];
            // These are read-only borrowed inputs, not general container aliases.
            let (value, actual) = if matches!(
                expected,
                Kind::Dictionary(_)
                    | Kind::Nested(_)
                    | Kind::Table
                    | Kind::Fixed(FixedKind::Matrix)
            ) {
                let actual = names
                    .get(word)
                    .copied()
                    .ok_or_else(|| "Supply the name of a checked collection.".to_string())?;
                (Term::Name(word), actual)
            } else {
                term(word, names)?
            };
            if actual != *expected {
                return Err(format!(
                    "Input {} of '{function}' needs {}, not {}.",
                    index + 1,
                    kind_name_with_article(*expected),
                    kind_name_with_article(actual)
                ));
            }
            args.push(value);
        }
        let value = Expression::LibraryCall(function, args);
        if let Some(name) = target {
            self.reject_constant(names, name)?;
            self.reject_iteration_replacement(name)?;
            if matches!(
                result,
                Kind::Table
                    | Kind::Dictionary(_)
                    | Kind::Nested(_)
                    | Kind::Fixed(FixedKind::Matrix)
            ) && names.contains_key(name)
            {
                return Err("Choose a fresh name for this new collection.".into());
            }
            if result == Kind::Table {
                let schema = table_schema(names, rest[2])?.to_vec();
                define(names, name, result)?;
                names.table_columns.insert(name, schema);
            } else {
                define(names, name, result)?;
            }
            Ok(Action::Set(name, value))
        } else {
            if matches!(
                result,
                Kind::Table
                    | Kind::Dictionary(_)
                    | Kind::Nested(_)
                    | Kind::Fixed(FixedKind::Matrix)
            ) {
                return Err(
                    "Store this new collection in a name before reading its values.".into(),
                );
            }
            Ok(Action::Show(value))
        }
    }

    #[inline(never)]
    fn parse_simple_action(
        &mut self,
        line: usize,
        tokens: &[&'a str],
        names: &mut Names<'a>,
        _depth: usize,
    ) -> Result<Action<'a>, String> {
        let action = match tokens {
            ["do", name] => {
                if !names.procedure_names.contains(name) {
                    if let Some(suggestion) = task_name_suggestion(names, name) {
                        return Err(format!(
                            "Unknown task procedure '{name}'. Did you mean '{suggestion}'?"
                        ));
                    }
                    return Err(format!("Unknown task procedure '{name}'."));
                }
                let Some(call) = task_call(&tokens[1..], names, true)? else {
                    return Err(format!("Task procedure '{name}' has no checked signature."));
                };
                self.reject_active_list_arguments(&call.arguments)?;
                Action::ProcedureCall(name, call.arguments)
            }
            ["do", name, "using", ..] => {
                if !names.procedure_names.contains(name) {
                    if let Some(suggestion) = task_name_suggestion(names, name) {
                        return Err(format!(
                            "Unknown task procedure '{name}'. Did you mean '{suggestion}'?"
                        ));
                    }
                    return Err(format!("Unknown task procedure '{name}'."));
                }
                let Some(call) = task_call(&tokens[1..], names, true)? else {
                    return Err(format!("Task procedure '{name}' has no checked signature."));
                };
                self.reject_active_list_arguments(&call.arguments)?;
                Action::ProcedureCall(name, call.arguments)
            }
            ["keep", name, "to", parts @ ..] => {
                if parts.is_empty() {
                    return Err("Add a value after 'to', like 'keep tax_rate to 0.15'.".into());
                }
                if names.contains_key(name) {
                    return Err(format!(
                        "'{name}' already exists. Choose a new name for this constant."
                    ));
                }
                let (value, kind) = expression(parts, names)?;
                define(names, name, kind)?;
                names.constants.insert(name);
                Action::Keep(name, value)
            }
            ["keep", name, "as", type_name, "to", parts @ ..] => {
                let expected = match *type_name {
                    "text" => Kind::Text,
                    "number" => Kind::Number,
                    "boolean" => Kind::Boolean,
                    _ => return Err("Choose 'text', 'number' or 'boolean' after 'as'.".into()),
                };
                if parts.is_empty() {
                    return Err("Add a value after 'to', like 'keep age as number to 18'.".into());
                }
                if names.contains_key(name) {
                    return Err(format!(
                        "'{name}' already exists. Choose a new name for this constant."
                    ));
                }
                let (value, found) = expression(parts, names)?;
                if expected != found {
                    return Err(format!(
                        "'{name}' is declared as {type_name}, but the value is {}.",
                        kind_name(found)
                    ));
                }
                define(names, name, expected)?;
                names.constants.insert(name);
                Action::Keep(name, value)
            }
            ["break"] => {
                if self.loop_depth == 0 {
                    return Err(
                        "Write 'break' only inside a repeat, range or for each loop.".into(),
                    );
                }
                Action::Break
            }
            ["stop", "repeating"] => {
                if self.loop_depth == 0 {
                    return Err(
                        "Write 'stop repeating' only inside a repeat, range or for each loop."
                            .into(),
                    );
                }
                Action::Break
            }
            ["continue"] => {
                if self.loop_depth == 0 {
                    return Err(
                        "Write 'continue' only inside a repeat, range or for each loop.".into(),
                    );
                }
                Action::Continue
            }
            ["give", "back", parts @ ..] => {
                if !self.task_return_allowed {
                    return Err("Give back a value only inside a task or procedure.".into());
                }
                if parts.is_empty() {
                    return Err("Add a value after 'give back', like 'give back 25'.".into());
                }
                let (value, kind) = expression(parts, names)?;
                self.return_kinds.push((line, kind));
                Action::GiveBack(value)
            }
            ["skip", "this", "item"] => {
                if self.loop_depth == 0 {
                    return Err(
                        "Write 'skip this item' only inside a repeat, range or for each loop."
                            .into(),
                    );
                }
                Action::Continue
            }
            [
                "set",
                name,
                "to",
                "array",
                "of",
                n,
                ty,
                "filled",
                "with",
                fill,
            ] if FIXED_CANDIDATE => {
                let kind = match *ty {
                    "numbers" => FixedKind::Numbers,
                    "text" => FixedKind::Text,
                    _ => return Err("Fixed arrays hold numbers or text.".into()),
                };
                fixed_creation(names, name, kind, n, None, fill)?
            }
            [
                "set",
                name,
                "to",
                "matrix",
                "of",
                r,
                "rows",
                "and",
                c,
                "columns",
                "filled",
                "with",
                fill,
            ] if FIXED_CANDIDATE => {
                fixed_creation(names, name, FixedKind::Matrix, r, Some(c), fill)?
            }
            ["set", "cell", row, ",", col, "of", name, "to", parts @ ..] if FIXED_CANDIDATE => {
                self.reject_constant(names, name)?;
                if names.get(name) != Some(&Kind::Fixed(FixedKind::Matrix)) {
                    return Err("Set a cell only in a matrix.".into());
                }
                let pos = FixedPosition(fixed_number(row, names)?, Some(fixed_number(col, names)?));
                let (value, kind) = expression(parts, names)?;
                if kind != Kind::Number {
                    return Err("Matrix cells hold numbers.".into());
                }
                Action::FixedReplace(name, pos, value)
            }
            ["replace", "item", idx, "of", name, "with", parts @ ..]
                if FIXED_CANDIDATE
                    && matches!(
                        names.get(name),
                        Some(Kind::Fixed(FixedKind::Text | FixedKind::Numbers))
                    ) =>
            {
                self.reject_constant(names, name)?;
                self.reject_iteration_mutation(name)?;
                let Some(Kind::Fixed(kind)) = names.get(name) else {
                    unreachable!()
                };
                let pos = FixedPosition(fixed_number(idx, names)?, None);
                let (value, found) = expression(parts, names)?;
                if found != kind.scalar() {
                    return Err(format!(
                        "This array holds {} only.",
                        kind_name(kind.scalar())
                    ));
                }
                Action::FixedReplace(name, pos, value)
            }
            [
                "set",
                name,
                "to",
                "nested",
                ty,
                "depth",
                d,
                "from",
                items @ ..,
            ] if NESTED_CANDIDATE => nested_creation(name, ty, d, items, names)?,
            ["set", name, "to", "record"] if !names.contains_key("record") => {
                let entries = self.record_body(names, line)?;
                let fields = entries
                    .iter()
                    .map(|entry| (entry.name, entry.kind))
                    .collect();
                define(names, name, Kind::Record)?;
                names.record_fields.insert(name, fields);
                Action::RecordCreate(name, entries)
            }
            ["set", name, "to", "an", "empty", "list", "of", "text"] => {
                self.reject_constant(names, name)?;
                self.reject_iteration_replacement(name)?;
                define(names, name, Kind::List(ElementKind::Text))?;
                Action::Set(name, Expression::ListEmpty(ElementKind::Text))
            }
            ["set", name, "to", "an", "empty", "list", "of", "numbers"] => {
                self.reject_constant(names, name)?;
                self.reject_iteration_replacement(name)?;
                define(names, name, Kind::List(ElementKind::Decimal))?;
                Action::Set(name, Expression::ListEmpty(ElementKind::Decimal))
            }
            ["set", name, "to", "an", "empty", "list", "of", "booleans"] => {
                self.reject_constant(names, name)?;
                self.reject_iteration_replacement(name)?;
                define(names, name, Kind::List(ElementKind::Boolean))?;
                Action::Set(name, Expression::ListEmpty(ElementKind::Boolean))
            }
            ["set", _name, "to", "an", "empty", "list", "of", ..] => {
                return Err(
                    "Choose 'text', 'numbers' or 'booleans' after 'an empty list of'.".into(),
                );
            }
            ["set", field, "of", record, "to", parts @ ..] if !parts.is_empty() => {
                self.reject_constant(names, record)?;
                let Some(Kind::Record) = names.get(record) else {
                    return Err(format!(
                        "'{record}' is not a record. Set it with a 'record' block first."
                    ));
                };
                let Some(expected) = names.record_field(record, field) else {
                    return Err(format!(
                        "This record does not have a field named '{field}'. Check the field names in its record."
                    ));
                };
                let (value, found) = expression(parts, names)?;
                if expected != found {
                    return Err(format!(
                        "This field holds {}, so it cannot be changed to {}.",
                        kind_name(expected),
                        kind_name(found)
                    ));
                }
                Action::RecordSet(record, field, value)
            }
            ["set", name, "as", type_name, "to", parts @ ..]
                if parts
                    .first()
                    .is_some_and(|task_name| names.task_names.contains(task_name)) =>
            {
                self.reject_constant(names, name)?;
                self.reject_iteration_replacement(name)?;
                let expected = match *type_name {
                    "text" => Kind::Text,
                    "number" => Kind::Number,
                    "boolean" => Kind::Boolean,
                    _ => {
                        return Err("Choose 'text', 'number' or 'boolean' after 'as'.".into());
                    }
                };
                let Some(call) = task_call(parts, names, false)? else {
                    return Err("Call this task with 'using' and its inputs.".into());
                };
                self.reject_active_list_arguments(&call.arguments)?;
                self.reject_active_list_arguments(&call.arguments)?;
                if expected != call.return_kind {
                    return Err(format!(
                        "'{name}' is declared as {type_name}, but the task returns {}.",
                        kind_name(call.return_kind)
                    ));
                }
                define(names, name, expected)?;
                Action::TaskAssign(name, call.name, call.arguments)
            }
            ["set", name, "as", type_name, "to", parts @ ..] => {
                self.reject_constant(names, name)?;
                let expected = match *type_name {
                    "text" => Kind::Text,
                    "number" => Kind::Number,
                    "boolean" => Kind::Boolean,
                    _ => {
                        return Err("Choose 'text', 'number' or 'boolean' after 'as'.".into());
                    }
                };
                if parts.is_empty() {
                    return Err("Add a value after 'to', like 'set age as number to 18'.".into());
                }
                if parts.len() > 1
                    && !has_operator(parts)
                    && parts[0].starts_with('"')
                    && parts[0].ends_with('"')
                    && !parts.get(1).is_some_and(|word| matches!(*word, "repeated"))
                    && !parts.get(1).is_some_and(|word| matches!(*word, "repeated"))
                {
                    return Err(
                        "The closing quote ends the text. Remove extra words or put them inside the quotes, like 'set message as text to \"Hello there\"'."
                            .into(),
                    );
                }
                if is_unquoted_phrase(parts, names) {
                    return Err(
                        "Put text in double quotes, like 'set message as text to \"Hello there\"'."
                            .into(),
                    );
                }
                let (value, found) = expression(parts, names)?;
                if expected != found {
                    return Err(format!(
                        "'{name}' is declared as {type_name}, but the value is {}.",
                        kind_name(found)
                    ));
                }
                define(names, name, expected)?;
                Action::Set(name, value)
            }
            ["set", name, "to", "copy", "of", source_name] => {
                self.reject_constant(names, name)?;
                self.reject_iteration_replacement(name)?;
                match names.get(source_name) {
                    Some(Kind::Record) => {
                        define(names, name, Kind::Record)?;
                        if let Some(fields) = names.record_fields.get(source_name).cloned() {
                            names.record_fields.insert(name, fields);
                        }
                        Action::RecordCopy(name, source_name)
                    }
                    Some(Kind::List(element_kind)) => {
                        let kind = *element_kind;
                        define(names, name, Kind::List(kind))?;
                        Action::Set(name, Expression::ListCopy(source_name))
                    }
                    _ => {
                        return Err(format!(
                            "'{source_name}' is not a list or record that can be copied."
                        ));
                    }
                }
            }
            ["set", name, "to", "map", list_name, "using", task_name] => {
                self.reject_constant(names, name)?;
                self.reject_iteration_replacement(name)?;
                let source_kind = list_kind(list_name, names)?;
                let source_kind = source_kind_for_element(source_kind);
                if names.procedure_names.contains(task_name) {
                    return Err(format!(
                        "Task '{task_name}' does not return a value, so it cannot map this list."
                    ));
                }
                let Some(task) = names.tasks.get(task_name) else {
                    if let Some(suggestion) = task_name_suggestion(names, task_name) {
                        return Err(format!(
                            "Unknown task '{task_name}'. Did you mean '{suggestion}'?"
                        ));
                    }
                    return Err(format!("Unknown task '{task_name}'."));
                };
                if task.parameters.len() != 1 {
                    return Err(format!(
                        "Task '{task_name}' needs exactly one input to map a list."
                    ));
                }
                if task.parameters[0].kind != source_kind {
                    return Err(format!(
                        "Task '{task_name}' expects {}, but this list holds {}.",
                        kind_name(task.parameters[0].kind),
                        kind_name(source_kind)
                    ));
                }
                if task.return_kind != source_kind {
                    return Err(format!(
                        "Task '{task_name}' must return {}, the kind held by this list.",
                        kind_name(source_kind)
                    ));
                }
                let element_kind = match source_kind {
                    Kind::Text => ElementKind::Text,
                    Kind::Number => ElementKind::Decimal,
                    Kind::Boolean => ElementKind::Boolean,
                    Kind::Queue(_)
                    | Kind::Dictionary(_)
                    | Kind::Table
                    | Kind::Tuple(_)
                    | Kind::Set(_)
                    | Kind::Nested(_)
                    | Kind::Fixed(_)
                    | Kind::List(_)
                    | Kind::Record
                    | Kind::BigDecimal
                    | Kind::Quantity => {
                        return Err("Only scalar lists can be mapped yet.".into());
                    }
                };
                define(names, name, Kind::List(element_kind))?;
                Action::ListMap(name, list_name, task_name)
            }
            ["set", name, "to", "filter", list_name, "using", task_name] => {
                self.reject_constant(names, name)?;
                self.reject_iteration_replacement(name)?;
                let source_kind = list_kind(list_name, names)?;
                let source_kind = source_kind_for_element(source_kind);
                if names.procedure_names.contains(task_name) {
                    return Err(format!(
                        "Task '{task_name}' does not return a value, so it cannot filter this list."
                    ));
                }
                let Some(task) = names.tasks.get(task_name) else {
                    if let Some(suggestion) = task_name_suggestion(names, task_name) {
                        return Err(format!(
                            "Unknown task '{task_name}'. Did you mean '{suggestion}'?"
                        ));
                    }
                    return Err(format!("Unknown task '{task_name}'."));
                };
                if task.parameters.len() != 1 {
                    return Err(format!(
                        "Task '{task_name}' needs exactly one input to filter a list."
                    ));
                }
                if task.parameters[0].kind != source_kind {
                    return Err(format!(
                        "Task '{task_name}' expects {}, but this list holds {}.",
                        kind_name(task.parameters[0].kind),
                        kind_name(source_kind)
                    ));
                }
                if task.return_kind != Kind::Boolean {
                    return Err(format!(
                        "Task '{task_name}' must return yes or no to filter this list."
                    ));
                }
                let element_kind = match source_kind {
                    Kind::Text => ElementKind::Text,
                    Kind::Number => ElementKind::Decimal,
                    Kind::Boolean => ElementKind::Boolean,
                    Kind::Queue(_)
                    | Kind::Dictionary(_)
                    | Kind::Table
                    | Kind::Tuple(_)
                    | Kind::Set(_)
                    | Kind::Nested(_)
                    | Kind::Fixed(_)
                    | Kind::List(_)
                    | Kind::Record
                    | Kind::BigDecimal
                    | Kind::Quantity => {
                        return Err("Only scalar lists can be filtered yet.".into());
                    }
                };
                define(names, name, Kind::List(element_kind))?;
                Action::ListFilter(name, list_name, task_name)
            }
            ["set", name, "to", parts @ ..]
                if parts
                    .first()
                    .is_some_and(|task_name| names.task_names.contains(task_name)) =>
            {
                self.reject_constant(names, name)?;
                self.reject_iteration_replacement(name)?;
                let Some(call) = task_call(parts, names, false)? else {
                    return Err("Call this task with 'using' and its inputs.".into());
                };
                self.reject_active_list_arguments(&call.arguments)?;
                define(names, name, call.return_kind)?;
                Action::TaskAssign(name, call.name, call.arguments)
            }
            ["set", name, "to", parts @ ..] => {
                self.reject_constant(names, name)?;
                if parts.is_empty() {
                    return Err("Add a value after 'to', like 'set price to 20'.".into());
                }
                if parts.get(1) == Some(&"using")
                    && let Some(candidate) = parts.first().copied()
                    && !names.tasks.contains_key(candidate)
                    && let Some(suggestion) = task_name_suggestion(names, candidate)
                {
                    return Err(format!(
                        "Unknown task '{candidate}'. Did you mean '{suggestion}'?"
                    ));
                }
                if parts.len() > 1
                    && !has_operator(parts)
                    && parts[0].starts_with('"')
                    && parts[0].ends_with('"')
                    && !parts.get(1).is_some_and(|word| matches!(*word, "repeated"))
                {
                    return Err(
                        "The closing quote ends the text. Remove extra words or put them inside the quotes, like 'set message to \"Hello there\"'."
                            .into(),
                    );
                }
                if is_unquoted_phrase(parts, names) {
                    return Err(
                        "Put text in double quotes, like 'set message to \"Hello there\"'.".into(),
                    );
                }
                let (value, kind) = expression(parts, names)?;
                if matches!(kind, Kind::List(_))
                    && !matches!(
                        value,
                        Expression::List(..)
                            | Expression::Split(..)
                            | Expression::ListCopy(_)
                            | Expression::ListReverse(_)
                            | Expression::ListCombine(_, _)
                            | Expression::ListSort(_)
                            | Expression::ListModes(_)
                            | Expression::ListUnique(_)
                            | Expression::ListRange(_, _, _)
                            | Expression::RecordFields(_)
                    )
                {
                    return Err(
                        "Make a new list with 'list of'. A list name cannot be copied yet.".into(),
                    );
                }
                if matches!(kind, Kind::List(_)) && self.iterating_lists.contains(name) {
                    return Err(format!(
                        "Do not replace '{name}' while looping through it. Use a different list inside this loop."
                    ));
                }
                if kind == Kind::Record {
                    return Err(
                            "Create a new record with a 'record' block. Record names cannot be copied yet."
                                .into(),
                    );
                }
                define(names, name, kind)?;
                Action::Set(name, value)
            }
            ["fail", "with", parts @ ..] if !parts.is_empty() => {
                let (message, kind) = expression(parts, names)?;
                if kind != Kind::Text {
                    return Err(
                        "The failure message must be text, like 'fail with \"Try again.\"'.".into(),
                    );
                }
                Action::Fail(message)
            }
            ["fail"] | ["fail", "with"] => {
                return Err(
                    "Add a message after 'fail with', like 'fail with \"Try again.\"'.".into(),
                );
            }
            ["fail", ..] => {
                return Err("Write 'fail with' followed by a text message.".into());
            }
            ["show"] => {
                return Err("Add a value to show, like 'show \"Hello\"'.".into());
            }
            ["show", first, rest @ ..]
                if !rest.is_empty()
                    && !has_operator(rest)
                    && first.starts_with('"')
                    && first.ends_with('"') =>
            {
                return Err(
                    "The closing quote ends the text. Remove extra words or put them inside the quotes, like 'show \"Hello there\"'."
                        .into(),
                );
            }
            ["show", "error", "message"] => Action::Show(Expression::ErrorMessage),
            ["show", parts @ ..] if is_unquoted_phrase(parts, names) => {
                return Err(
                    "Put multi-word text in double quotes, like 'show \"Hello there\"'.".into(),
                );
            }
            ["show", parts @ ..] => Action::Show(expression(parts, names)?.0),
            ["ask", "for", "text", "as", name] => {
                self.reject_constant(names, name)?;
                define(names, name, Kind::Text)?;
                Action::Ask(name, Kind::Text)
            }
            ["ask", "for", "a", "number", "as", name] => {
                self.reject_constant(names, name)?;
                define(names, name, Kind::Number)?;
                Action::Ask(name, Kind::Number)
            }
            ["add", parts @ ..] => {
                let Some(to) = parts.iter().rposition(|word| *word == "to") else {
                    return Err("Write 'add \"orange\" to fruits'.".into());
                };
                if to == 0 || to + 2 != parts.len() {
                    return Err("Write 'add \"orange\" to fruits'.".into());
                }
                let name = parts[to + 1];
                self.reject_constant(names, name)?;
                self.reject_iteration_mutation(name)?;
                let expected = list_kind(name, names)?;
                let (item, item_kind) = expression(&parts[..to], names)?;
                let Some(found) = source_element_kind(item_kind) else {
                    return Err("Lists cannot contain other lists.".into());
                };
                if found != expected {
                    return Err(list_kind_mismatch(expected, found));
                }
                Action::ListAdd(name, item)
            }
            ["insert", parts @ ..] => {
                let Some(at) = parts.iter().position(|word| *word == "at") else {
                    return Err("Write 'insert 15 at position 2 of numbers'.".into());
                };
                if at == 0 || parts.get(at + 1) != Some(&"position") {
                    return Err("Write 'insert 15 at position 2 of numbers'.".into());
                }
                let index = parts.get(at + 2).copied();
                let Some(index) = index else {
                    return Err("Add a one-based position, like 2.".into());
                };
                if parts.get(at + 3) != Some(&"of") {
                    return Err("Write 'insert 15 at position 2 of numbers'.".into());
                }
                let name = parts.get(at + 4).copied();
                if at + 5 != parts.len() {
                    return Err("Write 'insert 15 at position 2 of numbers'.".into());
                }
                let Some(name) = name else {
                    return Err("Add the list name after 'of'.".into());
                };
                self.reject_constant(names, name)?;
                self.reject_iteration_mutation(name)?;
                let expected = list_kind(name, names)?;
                let (item, item_kind) = expression(&parts[..at], names)?;
                let Some(found) = source_element_kind(item_kind) else {
                    return Err("Lists cannot contain other lists.".into());
                };
                if found != expected {
                    return Err(list_kind_mismatch(expected, found));
                }
                let (index, index_kind) = term(index, names)?;
                if index_kind != Kind::Number {
                    return Err("Use a positive whole number for an item position, like 2.".into());
                }
                Action::ListInsert(name, index, item)
            }
            ["clear", name] => {
                if matches!(names.get(name), Some(Kind::Record)) {
                    self.reject_constant(names, name)?;
                    Action::RecordClear(name)
                } else {
                    self.reject_constant(names, name)?;
                    self.reject_iteration_mutation(name)?;
                    list_kind(name, names)?;
                    Action::ListClear(name)
                }
            }
            ["clear", ..] => {
                return Err("Write 'clear numbers' to remove every item.".into());
            }
            ["remove", "item", index, "from", name] => {
                self.reject_constant(names, name)?;
                self.reject_iteration_mutation(name)?;
                list_kind(name, names)?;
                let (index, kind) = term(index, names)?;
                if kind != Kind::Number {
                    return Err("Use a positive whole number for an item number, like 1.".into());
                }
                Action::ListRemove(name, index)
            }
            ["replace", "item", index, "of", name, "with", parts @ ..] if !parts.is_empty() => {
                self.reject_constant(names, name)?;
                self.reject_iteration_mutation(name)?;
                let expected = list_kind(name, names)?;
                let (index, index_kind) = term(index, names)?;
                if index_kind != Kind::Number {
                    return Err("Use a positive whole number for an item number, like 1.".into());
                }
                let (item, item_kind) = expression(parts, names)?;
                let Some(found) = source_element_kind(item_kind) else {
                    return Err("Lists cannot contain other lists.".into());
                };
                if found != expected {
                    return Err(list_kind_mismatch(expected, found));
                }
                Action::ListReplace(name, index, item)
            }
            ["remove", ..] => {
                return Err("Write 'remove item 2 from fruits'.".into());
            }
            ["replace", "every", rest @ ..] => {
                let help = "Write 'replace every \"cat\" with \"dog\" in story'.";
                let Some(in_at) = rest.iter().rposition(|word| *word == "in") else {
                    return Err(help.into());
                };
                if in_at + 2 != rest.len() {
                    return Err(help.into());
                }
                let Some(with_at) = rest[..in_at].iter().position(|word| *word == "with") else {
                    return Err(help.into());
                };
                if with_at == 0 || with_at + 1 == in_at {
                    return Err(help.into());
                }
                let name = rest[in_at + 1];
                self.reject_constant(names, name)?;
                match names.get(name) {
                    Some(Kind::Text) => {}
                    Some(kind) => {
                        return Err(format!(
                            "'replace every' changes text. '{name}' is {}.",
                            kind_name_with_article(*kind)
                        ));
                    }
                    None => {
                        return Err(format!(
                            "'{name}' might have no value here. Set it to text first."
                        ));
                    }
                }
                let (old, old_kind) = expression(&rest[..with_at], names)?;
                let (new, new_kind) = expression(&rest[with_at + 1..in_at], names)?;
                if old_kind != Kind::Text || new_kind != Kind::Text {
                    return Err("Replace text with text, like 'replace every \"cat\" with \"dog\" in story'. Use 'text from' for a number.".into());
                }
                if is_empty_text_literal(&old) {
                    return Err("Look for at least one character to replace.".into());
                }
                Action::TextReplace(name, old, new)
            }
            ["replace", ..] => {
                return Err("Write 'replace item 1 of scores with 95'.".into());
            }
            ["ask", "for", "text"] => {
                return Err("Add 'as' and a name, like 'ask for text as name'.".into());
            }
            ["ask", "for", "text", "as"] => {
                return Err("Add a name after 'as', like 'ask for text as name'.".into());
            }
            ["ask", "for", "a", "number"] => {
                return Err("Add 'as' and a name, like 'ask for a number as age'.".into());
            }
            ["ask", "for", "a", "number", "as"] => {
                return Err("Add a name after 'as', like 'ask for a number as age'.".into());
            }
            ["set", _, "as"] => {
                return Err("Choose 'text', 'number' or 'boolean' after 'as'.".into());
            }
            ["set", _, "as", type_name] if !matches!(*type_name, "text" | "number" | "boolean") => {
                return Err("Choose 'text', 'number' or 'boolean' after 'as'.".into());
            }
            ["set", name, "as", type_name] => {
                return Err(format!(
                    "Add 'to' and a value, like 'set {name} as {type_name} to 18'."
                ));
            }
            ["set", rest @ ..] => {
                let to = rest.iter().position(|w| *w == "to").unwrap_or(0);
                return Err(spaced_name(&rest[..to]).unwrap_or_else(|| {
                    "Try 'set price to 20'. Use 'is' only for comparisons.".into()
                }));
            }
            ["ask", "for", "text", "as", rest @ ..]
            | ["ask", "for", "a", "number", "as", rest @ ..]
                if spaced_name(rest).is_some() =>
            {
                return Err(spaced_name(rest).unwrap());
            }
            ["ask", ..] => {
                return Err("Try 'ask for text as name' or 'ask for a number as age'.".into());
            }
            ["end"] => {
                return Err("Write 'end if', 'end repeat', 'end for' or 'end try'.".into());
            }
            ["otherwise", ..] => {
                return Err(
                    "Check the matching 'if', 'repeat', 'for each' or 'try' above this line. Use 'otherwise' inside an 'if', like 'if age is 18', or inside a 'try'."
                        .into(),
                );
            }
            ["end", ..] => {
                return Err(
                    "Check the matching 'if', 'repeat', 'for each' or 'try' above this line."
                        .into(),
                );
            }
            _ => {
                let message = near_miss(tokens);
                if message == START_WORDS {
                    return Err(command_error(tokens.first().copied().unwrap_or_default()));
                }
                return Err(message);
            }
        };
        Ok(action)
    }

    fn block(&mut self, names: &mut Names<'a>, depth: usize) -> Result<Program<'a>, String> {
        if depth > 32 {
            return Err("Too many blocks inside each other. Use at most 32 levels.".into());
        }
        let mut steps = Vec::new();
        while let Some((_, tokens)) = self.lines.peek() {
            if depth > 0
                && (tokens.first() == Some(&"otherwise") || matches!(tokens.as_slice(), ["end", _]))
            {
                break;
            }
            let (line, tokens) = self.lines.next().unwrap();
            self.line = line;
            // Select the method before calling it: separate Result<Action>
            // temporaries for every match arm otherwise inflate recursive frames.
            let parse: StatementParser<'a> = match tokens.as_slice() {
                ["set", _, "to", "library", function, ..] | ["show", "library", function, ..]
                    if function.contains('.') =>
                {
                    Self::parse_library_action
                }
                ["if", ..] => Self::parse_if_action,
                ["try", ..] => Self::parse_try_action,
                ["count", "from", ..] | ["repeat", "each", _, "from", ..] => {
                    Self::parse_range_action
                }
                ["repeat", "while" | "until", ..] => Self::parse_repeat_action,
                ["repeat", parts @ ..] if parts.last() == Some(&"times") => {
                    Self::parse_counted_repeat_action
                }
                ["repeat", ..] => Self::parse_repeat_action,
                ["for", ..] => Self::parse_for_action,
                ["set", _, "to", "table"]
                    if cfg!(feature = "candidate-tables") && !names.contains_key("table") =>
                {
                    Self::parse_table_action
                }
                ["set", "cell", _, "of", "row", ..] | ["remove", "row", _, "from", _]
                    if cfg!(feature = "candidate-tables") =>
                {
                    Self::parse_table_action
                }
                ["add", "row", .., "to", name]
                    if cfg!(feature = "candidate-tables")
                        && names.get(name) == Some(&Kind::Table) =>
                {
                    Self::parse_table_action
                }
                ["set", _, "to", "transpose", "of", name]
                    if FIXED_CANDIDATE
                        && names.get(name) == Some(&Kind::Fixed(FixedKind::Matrix)) =>
                {
                    Self::parse_matrix_operation
                }
                ["set", _, "to", _, "matrix", "added", "to", _, "matrix"]
                | ["set", _, "to", _, "matrix", "scaled", "by", _]
                | ["set", _, "to", _, "matrix", "multiplied", "by", _, "matrix"]
                    if FIXED_CANDIDATE =>
                {
                    Self::parse_matrix_operation
                }
                ["set", _, ",", .., "from", _] if cfg!(feature = "candidate-tuples") => {
                    Self::parse_tuple_unpack
                }
                ["set", _, "to", "an", "empty", "set", "of", ..]
                    if cfg!(feature = "candidate-sets") =>
                {
                    Self::parse_set_action
                }
                ["add", .., "to", name] | ["remove", .., "from", name] | ["show", name]
                    if cfg!(feature = "candidate-sets")
                        && matches!(names.get(name), Some(Kind::Set(_))) =>
                {
                    Self::parse_set_action
                }
                ["set", _, "to", "an", "empty", "dictionary", "of", ..]
                | ["set", "key", _, "of", _, "to", ..]
                | ["set", _, "to", "value", "of", "key", ..]
                | ["remove", "key", ..]
                | ["set", _, "to", "number", "of", "keys", "in", _]
                    if cfg!(feature = "candidate-dictionaries") =>
                {
                    Self::parse_dictionary_action
                }
                ["set", _, "to", "an", "empty", "queue", "of", ..]
                | ["set", _, "to", "an", "empty", "priority", "queue", "of", ..]
                | ["set", _, "to", "dequeue", "from", ..]
                | ["enqueue", ..]
                    if cfg!(feature = "candidate-queues") =>
                {
                    Self::parse_queue_action
                }
                ["set", _, "to", "keys", "of", name]
                    if cfg!(feature = "candidate-dictionaries")
                        && matches!(names.get(name), Some(Kind::Dictionary(_))) =>
                {
                    Self::parse_dictionary_action
                }
                _ => Self::parse_simple_action,
            };
            let action = parse(self, line, &tokens, names, depth)?;
            steps.push(Step { line, action });
        }
        Ok(Program {
            steps,
            tasks: Vec::new(),
            procedures: Vec::new(),
        })
    }
}

const MAX_TASKS: usize = 64;
const MAX_TASK_PARAMETERS: usize = 32;

#[derive(Clone)]
struct RawTask<'a> {
    line: usize,
    header: Vec<&'a str>,
    body: Vec<(usize, Vec<&'a str>)>,
}

type SourceLine<'a> = (usize, Vec<&'a str>);
type SourceError = (usize, String);

struct TaskSections<'a> {
    main: Vec<SourceLine<'a>>,
    tasks: Vec<RawTask<'a>>,
}

fn split_tasks<'a>(lines: Vec<SourceLine<'a>>) -> Result<TaskSections<'a>, SourceError> {
    let mut main = Vec::new();
    let mut tasks = Vec::new();
    let mut index = 0;
    let mut defining_tasks = false;
    while index < lines.len() {
        if lines[index].1.first() != Some(&"task") {
            if defining_tasks {
                return Err((
                    lines[index].0,
                    "Put the main steps before task definitions.".into(),
                ));
            }
            main.push(lines[index].clone());
            index += 1;
            continue;
        }
        defining_tasks = true;
        if tasks.len() == MAX_TASKS {
            return Err((
                lines[index].0,
                format!("A program can define at most {MAX_TASKS} tasks."),
            ));
        }
        let (line, header) = lines[index].clone();
        index += 1;
        let body_start = index;
        while index < lines.len() && lines[index].1.as_slice() != ["end", "task"] {
            if lines[index].1.first() == Some(&"task") {
                return Err((lines[index].0, "Tasks cannot be nested.".into()));
            }
            index += 1;
        }
        if index == lines.len() {
            return Err((line, "Close this task with 'end task'.".into()));
        }
        tasks.push(RawTask {
            line,
            header,
            body: lines[body_start..index].to_vec(),
        });
        index += 1;
    }
    Ok(TaskSections { main, tasks })
}

fn task_header<'a>(
    raw: &RawTask<'a>,
    task_names: &HashSet<&'a str>,
) -> Result<(&'a str, Vec<TaskParameter<'a>>), (usize, String)> {
    let invalid = |message: &str| (raw.line, message.to_string());
    let [_, task_name, header_parts @ ..] = raw.header.as_slice() else {
        return Err(invalid(
            "Write a task like 'task double' or 'task double using value as number'.",
        ));
    };
    if !is_valid_name(task_name) || task_name.len() > 64 {
        return Err(invalid(
            "Choose a lowercase task name like 'double' or 'split_bill'.",
        ));
    }
    if header_parts.is_empty() {
        return Ok((task_name, Vec::new()));
    }
    let Some(parameters) = header_parts.strip_prefix(&["using"]) else {
        return Err(invalid(
            "Add 'using' before the task inputs, like 'task double using value as number'.",
        ));
    };
    if parameters.is_empty() {
        return Err(invalid(
            "Add an input after 'using', like 'task double using value as number'.",
        ));
    }
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for parameter in parameters.split(|word| *word == ",") {
        if parameter.len() != 3
            && !(parameter.len() == 5 && parameter[1..4] == ["as", "list", "of"])
        {
            return Err(invalid(
                "Write each input as 'name as text', 'name as number', 'name as boolean' or 'name as list of text/number/boolean'.",
            ));
        }
        if parameter.len() == 3 && parameter[1] != "as" {
            return Err(invalid(
                "Write each input as 'name as text', 'name as number', 'name as boolean' or 'name as list of text/number/boolean'.",
            ));
        }
        let name = parameter[0];
        if !is_valid_name(name) || name.len() > 64 || task_names.contains(name) {
            return Err(invalid(
                "Choose a new lowercase input name that is not a task name.",
            ));
        }
        if !seen.insert(name) {
            return Err(invalid("Each task input needs a different name."));
        }
        let kind = if parameter.len() == 3 {
            match parameter[2] {
                "text" => Kind::Text,
                "number" => Kind::Number,
                "boolean" => Kind::Boolean,
                _ => {
                    return Err(invalid(
                        "Choose 'text', 'number', 'boolean' or 'list of text/number/boolean' for each task input.",
                    ));
                }
            }
        } else {
            match parameter[4] {
                "text" => Kind::List(ElementKind::Text),
                "number" => Kind::List(ElementKind::Decimal),
                "boolean" => Kind::List(ElementKind::Boolean),
                _ => {
                    return Err(invalid(
                        "Choose 'text', 'number' or 'boolean' after 'list of' in a task input.",
                    ));
                }
            }
        };
        if result.len() == MAX_TASK_PARAMETERS {
            return Err((
                raw.line,
                format!("A task can have at most {MAX_TASK_PARAMETERS} inputs."),
            ));
        }
        result.push(TaskParameter { name, kind });
    }
    if result.is_empty() {
        return Err(invalid("Add at least one task input."));
    }
    Ok((task_name, result))
}

// A block may finish normally or transfer to its enclosing loop. A return is
// represented by neither kind of exit. Resource/data faults are handled by the
// runtime (including the enclosing try), not by this structural analysis.
fn block_exits(program: &Program<'_>) -> (bool, bool) {
    let mut normal = true;
    let mut loop_control = false;
    for step in &program.steps {
        if !normal {
            break;
        }
        let (next_normal, next_loop_control) = match &step.action {
            Action::GiveBack(_) => (false, false),
            Action::Break | Action::Continue => (false, true),
            Action::If(_, yes, no, _) | Action::Try(yes, no, _) => {
                let (yes_normal, yes_loop) = block_exits(yes);
                let (no_normal, no_loop) = block_exits(no);
                (yes_normal || no_normal, yes_loop || no_loop)
            }
            Action::RepeatUntil(_, body) => {
                // The body runs at least once. A body that always returns does
                // not fall through; otherwise a condition or break may exit.
                let (body_normal, body_loop) = block_exits(body);
                (body_normal || body_loop, false)
            }
            // Other loops can execute zero times; a conservative check does
            // not assume that a particular loop condition or range is true.
            _ => (true, false),
        };
        normal = next_normal;
        loop_control |= next_loop_control;
    }
    (normal, loop_control)
}

fn block_returns(program: &Program<'_>) -> bool {
    block_exits(program) == (false, false)
}

fn task_definition<'a>(
    raw: RawTask<'a>,
    name: &'a str,
    parameters: Vec<TaskParameter<'a>>,
    task_names: &HashSet<&'a str>,
    procedure_names: &HashSet<&'a str>,
    signatures: &HashMap<&'a str, TaskSignature<'a>>,
) -> Result<TaskDefinition<'a>, (usize, String)> {
    let mut names = Names::new();
    names.task_names.clone_from(task_names);
    names.procedure_names.clone_from(procedure_names);
    names.tasks.clone_from(signatures);
    for parameter in &parameters {
        names.insert(parameter.name, parameter.kind);
    }
    let mut parser = Parser {
        lines: raw.body.clone().into_iter().peekable(),
        line: raw.line,
        iterating_lists: Vec::new(),
        loop_depth: 0,
        task_return_allowed: true,
        return_kinds: Vec::new(),
    };
    let body = parser
        .block(&mut names, 0)
        .map_err(|why| (parser.line, why))?;
    // Return kinds were checked in their original lexical environment while
    // parsing each step. Do not reparse a nested return with post-block names.
    let Some(&(return_line, return_kind)) = parser.return_kinds.last() else {
        return Err((
            raw.line,
            "End a task with 'give back value' to return its result.".into(),
        ));
    };
    for &(line, kind) in &parser.return_kinds {
        if kind != return_kind {
            let why = if matches!(kind, Kind::Tuple(_)) || matches!(return_kind, Kind::Tuple(_)) {
                "Every tuple task return must have the same ordered scalar kinds and arity.".into()
            } else {
                format!(
                    "Every task return must have the same kind; expected {}, not {}.",
                    kind_name(return_kind),
                    kind_name(kind)
                )
            };
            return Err((line, why));
        }
    }
    if !block_returns(&body) {
        return Err((
            raw.line,
            "Every path through a returning task must give back a value. Add a final 'give back' for any path that can finish without one.".into(),
        ));
    }
    if !matches!(
        return_kind,
        Kind::Text
            | Kind::Number
            | Kind::Boolean
            | Kind::List(ElementKind::Text)
            | Kind::List(ElementKind::Number)
            | Kind::List(ElementKind::Decimal)
            | Kind::List(ElementKind::Boolean)
            | Kind::Tuple(_)
    ) {
        return Err((
            return_line,
            "Tasks can return text, numbers, yes/no values, bounded lists or fixed tuples.".into(),
        ));
    }
    Ok(TaskDefinition {
        name,
        parameters,
        return_kind,
        body,
    })
}

fn source_sections<'a>(
    source: &'a str,
    preceding_lines: usize,
) -> Result<TaskSections<'a>, SourceError> {
    let mut lines = Vec::new();
    for (index, text) in source.trim_start_matches('\u{feff}').lines().enumerate() {
        let trimmed = text.trim();
        if trimmed.is_empty() || is_note_line(trimmed) {
            continue;
        }
        let line = preceding_lines + index + 1;
        lines.push((line, words(trimmed).map_err(|why| (line, why))?));
    }
    split_tasks(lines)
}

pub(super) fn check_project<'a>(
    source: &'a str,
    task_sources: &[&'a str],
) -> Result<Program<'a>, String> {
    let error = |line: usize, why: String| format!("Line {line}: {why} No steps ran.");
    let TaskSections {
        main: main_lines,
        tasks: mut raw_tasks,
    } = source_sections(source, 0).map_err(|(line, why)| error(line, why))?;
    let mut preceding_lines = source.trim_start_matches('\u{feff}').lines().count();
    for &task_source in task_sources {
        // Parse each file's boundaries independently. An unfinished task in
        // one file must never be completed by tokens from a different file.
        let sections = source_sections(task_source, preceding_lines)
            .map_err(|(line, why)| error(line, why))?;
        if let Some((line, _)) = sections.main.first() {
            return Err(error(
                *line,
                "A task file may contain only tasks and notes. Put main steps in the entry program."
                    .into(),
            ));
        }
        if sections.tasks.len() > MAX_TASKS - raw_tasks.len() {
            let line = sections.tasks[MAX_TASKS - raw_tasks.len()].line;
            return Err(error(
                line,
                format!("A program can define at most {MAX_TASKS} tasks."),
            ));
        }
        raw_tasks.extend(sections.tasks);
        preceding_lines += task_source.trim_start_matches('\u{feff}').lines().count();
    }
    let mut task_names = HashSet::new();
    for task in &raw_tasks {
        let Some(task_name) = task.header.get(1).copied() else {
            return Err(error(
                task.line,
                "Write a task like 'task double using value as number'.".into(),
            ));
        };
        if !task_names.insert(task_name) {
            return Err(error(
                task.line,
                format!("Task '{task_name}' is defined more than once."),
            ));
        }
    }
    let procedure_names: HashSet<_> = raw_tasks
        .iter()
        .filter(|raw| {
            !raw.body
                .iter()
                .any(|(_, tokens)| tokens.starts_with(&["give", "back"]))
        })
        .map(|raw| raw.header[1])
        .collect();
    let mut call_graph: HashMap<&'a str, Vec<&'a str>> = HashMap::new();
    for task in &raw_tasks {
        let task_name = task.header[1];
        let mut calls = Vec::new();
        for (_, line) in &task.body {
            if let Some(to) = line.iter().position(|word| *word == "to")
                && let Some(&called) = line.get(to + 1)
                && task_names.contains(called)
                && !calls.contains(&called)
            {
                calls.push(called);
            }
        }
        call_graph.insert(task_name, calls);
    }

    fn visit_task<'a>(
        task: &'a str,
        graph: &HashMap<&'a str, Vec<&'a str>>,
        visiting: &mut Vec<&'a str>,
        visited: &mut HashSet<&'a str>,
    ) -> Option<Vec<&'a str>> {
        if let Some(index) = visiting.iter().position(|name| *name == task) {
            let mut cycle = visiting[index..].to_vec();
            cycle.push(task);
            return Some(cycle);
        }
        if visited.contains(task) {
            return None;
        }
        visiting.push(task);
        if let Some(calls) = graph.get(task) {
            for called in calls {
                if let Some(cycle) = visit_task(called, graph, visiting, visited) {
                    return Some(cycle);
                }
            }
        }
        visiting.pop();
        visited.insert(task);
        None
    }

    let mut visiting = Vec::new();
    let mut visited = HashSet::new();
    // Walk tasks in source order, not hash order, so the reported cycle is the
    // same on every run and platform.
    for task in &raw_tasks {
        let task_name = task.header[1];
        if let Some(cycle) = visit_task(task_name, &call_graph, &mut visiting, &mut visited) {
            return Err(error(
                1,
                format!(
                    "Recursive task calls are not supported: {}.",
                    cycle
                        .iter()
                        .map(|name| format!("'{name}'"))
                        .collect::<Vec<_>>()
                        .join(" -> ")
                ),
            ));
        }
    }

    let mut signatures = HashMap::new();
    let mut parsed_headers = Vec::new();
    for raw in &raw_tasks {
        let (name, parameters) =
            task_header(raw, &task_names).map_err(|(line, why)| error(line, why))?;
        signatures.insert(
            name,
            TaskSignature {
                parameters: parameters.clone(),
                return_kind: Kind::Number,
            },
        );
        parsed_headers.push((name, parameters));
    }

    // Return kinds are established from task bodies by task_definition. Rebuild
    // signatures once those definitions are available.
    let mut tasks = Vec::new();
    let mut task_order = Vec::new();
    let mut known = procedure_names.clone();
    while known.len() < task_names.len() {
        let mut advanced = false;
        for raw in &raw_tasks {
            let name = raw.header[1];
            if !known.contains(name) && call_graph[name].iter().all(|called| known.contains(called))
            {
                known.insert(name);
                task_order.push(raw.clone());
                advanced = true;
            }
        }
        if !advanced {
            return Err(error(
                1,
                "Task return dependencies could not be resolved.".into(),
            ));
        }
    }
    for raw in task_order {
        let name = raw.header.get(1).copied().expect("task name checked above");
        if procedure_names.contains(name) {
            continue;
        }
        let parameters = parsed_headers
            .iter()
            .find(|(candidate, _)| *candidate == name)
            .map(|(_, parameters)| parameters.clone())
            .expect("task header exists");
        let task = task_definition(
            raw,
            name,
            parameters,
            &task_names,
            &procedure_names,
            &signatures,
        )
        .map_err(|(line, why)| error(line, why))?;
        signatures.insert(
            name,
            TaskSignature {
                parameters: task.parameters.clone(),
                return_kind: task.return_kind,
            },
        );
        tasks.push(task);
    }
    let mut procedures = Vec::new();
    for raw in &raw_tasks {
        let name = raw.header[1];
        if procedure_names.contains(name) {
            let (_, parameters) =
                task_header(raw, &task_names).map_err(|(line, why)| error(line, why))?;
            let mut names = Names::new();
            names.task_names.clone_from(&task_names);
            names.procedure_names.clone_from(&procedure_names);
            names.tasks.clone_from(&signatures);
            for parameter in &parameters {
                names.insert(parameter.name, parameter.kind);
            }
            let mut parser = Parser {
                lines: raw.body.clone().into_iter().peekable(),
                line: raw.line,
                iterating_lists: Vec::new(),
                loop_depth: 0,
                task_return_allowed: false,
                return_kinds: Vec::new(),
            };
            let body = parser
                .block(&mut names, 0)
                .map_err(|why| error(parser.line, why))?;
            procedures.push(ProcedureDefinition {
                name,
                parameters,
                body,
            });
        }
    }
    let mut names = Names::new();
    names.task_names = task_names;
    names.procedure_names = procedure_names;
    names.tasks = signatures;
    let mut parser = Parser {
        lines: main_lines.into_iter().peekable(),
        line: 1,
        iterating_lists: Vec::new(),
        loop_depth: 0,
        task_return_allowed: false,
        return_kinds: Vec::new(),
    };
    let mut program = parser
        .block(&mut names, 0)
        .map_err(|why| error(parser.line, why))?;
    program.tasks = tasks;
    program.procedures = procedures;
    Ok(program)
}
