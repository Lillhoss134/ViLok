use super::*;

// Closed, versioned catalog. Names and signatures are Rust code, never
// registrations supplied by a program. There is no symbol/module loading.
pub(super) const VERSION: &str = if EXTENDED { "1.2.0-candidate" } else { "1.2.0" };

/// Catalog 1.1.0 switches on the eight extension functions that add new
/// meaning. Ordinary builds can name them whenever the pure library is on.
const APPROVED_EXTRA: [&str; 8] = [
    "math.truncate",
    "math.factorial",
    "math.combinations",
    "math.permutations",
    "stats.product",
    "stats.variance",
    "stats.sample_variance",
    "text.reverse",
];

/// Catalog 1.2.0 adds thirteen calls with new meaning: one-sided trimming,
/// exact prefix/suffix removal, last-match search, a number check for typed
/// answers, standard deviations, weighted means, running and windowed totals
/// and percent change. None repeats core wording, and none touches the host.
const CATALOG_1_2: [&str; 13] = [
    "text.trim_start",
    "text.trim_end",
    "text.remove_prefix",
    "text.remove_suffix",
    "text.find_last",
    "text.is_number",
    "math.percent_change",
    "stats.standard_deviation",
    "stats.sample_standard_deviation",
    "stats.weighted_mean",
    "stats.cumulative_sums",
    "stats.sliding_sums",
    "stats.moving_averages",
];

/// The other sixteen extension entries repeat wording that the core already
/// has (`sum of`, `square root of`, `split ... at` and so on). They are
/// compiled and unit-tested in every build, but a program can only name them
/// when the host opts in with `candidate-library-extended`.
const EXTENDED: bool = cfg!(feature = "candidate-library-extended");

fn available(name: &str) -> bool {
    EXTENDED || APPROVED_EXTRA.contains(&name) || CATALOG_1_2.contains(&name)
}

pub(super) fn signature(name: &str) -> Option<(Vec<Kind>, Kind)> {
    match name.split_once('.')?.0 {
        "text" => library_text::signature(name).or_else(|| {
            available(name)
                .then(|| library_text_extra::signature(name))
                .flatten()
        }),
        "json" => library_json::signature(name),
        "csv" => library_csv::signature(name),
        "units" => library_units::signature(name),
        #[cfg(feature = "candidate-numerical-helpers")]
        "numerics" => library_numerics::signature(name),
        "math" if available(name) => library_math::signature(name),
        "stats" if available(name) => library_stats::signature(name),
        #[cfg(feature = "candidate-pattern-matching")]
        "pattern" => library_pattern::signature(name),
        #[cfg(feature = "candidate-uri-utils")]
        "uri" => library_uri::signature(name),
        #[cfg(feature = "candidate-markup-data")]
        "markup" => library_markup::signature(name),
        _ => None,
    }
}

pub(super) fn call(
    name: &str,
    terms: &[Term<'_>],
    values: &Values<'_>,
    value_limit: usize,
    budget: &EvalBudget,
) -> Result<Value, Fault> {
    if !cfg!(feature = "candidate-library") {
        return Err("This build has opted out of the pure library.".into());
    }
    let (expected, result) =
        signature(name).ok_or_else(|| Fault::from("Unknown pure library function."))?;
    if expected.len() != terms.len() {
        return Err("Library call has the wrong number of inputs.".into());
    }
    budget
        .lists
        .charge_steps(1 + terms.len())
        .map_err(|e| e.to_string())?;
    let mut args = Vec::new();
    args.try_reserve_exact(terms.len())
        .map_err(|_| Fault::from("Could not reserve library inputs."))?;
    for (term, kind) in terms.iter().zip(expected) {
        let value = term.get(values);
        if value.kind() != kind {
            return Err("A pure library input has the wrong kind.".into());
        }
        args.push(value);
    }
    let value = match name.split_once('.').map(|(prefix, _)| prefix) {
        Some("text") if library_text::signature(name).is_some() => {
            library_text::call(name, args, value_limit, budget)
        }
        Some("text") => library_text_extra::call(name, args, value_limit, budget),
        Some("math") => library_math::call(name, args, budget),
        Some("stats") => library_stats::call(name, args, budget),
        Some("json") => library_json::call(name, args, value_limit, budget),
        Some("csv") => library_csv::call(name, args, value_limit, budget),
        Some("units") => library_units::call(name, args, value_limit, budget),
        #[cfg(feature = "candidate-numerical-helpers")]
        Some("numerics") => library_numerics::call(name, args, budget),
        #[cfg(feature = "candidate-pattern-matching")]
        Some("pattern") => library_pattern::call(name, args, value_limit, budget),
        #[cfg(feature = "candidate-uri-utils")]
        Some("uri") => library_uri::call(name, args, value_limit, budget),
        #[cfg(feature = "candidate-markup-data")]
        Some("markup") => library_markup::call(name, args, value_limit, budget),
        _ => Err("Unknown pure library function.".into()),
    }?;
    if value.kind() != result {
        return Err("The pure library returned an unexpected value kind.".into());
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_switched_on_extension_name_has_a_signature() {
        for name in APPROVED_EXTRA {
            let known = library_math::signature(name)
                .or_else(|| library_stats::signature(name))
                .or_else(|| library_text_extra::signature(name));
            assert!(known.is_some(), "{name}");
            assert!(signature(name).is_some(), "{name}");
        }
    }

    #[test]
    fn catalog_1_2_names_are_on_and_have_signatures() {
        for name in CATALOG_1_2 {
            assert!(signature(name).is_some(), "{name}");
            assert!(!APPROVED_EXTRA.contains(&name), "{name} is listed twice");
        }
    }

    #[test]
    fn repeated_wording_stays_behind_the_opt_in() {
        for name in [
            "math.absolute",
            "math.floor",
            "math.ceiling",
            "math.minimum",
            "math.maximum",
            "math.power",
            "math.square_root",
            "stats.sum",
            "stats.mean",
            "stats.minimum",
            "stats.maximum",
            "text.repeat",
            "text.count",
            "text.replace",
            "text.split",
            "text.join",
        ] {
            assert_eq!(signature(name).is_some(), EXTENDED, "{name}");
        }
    }
}
