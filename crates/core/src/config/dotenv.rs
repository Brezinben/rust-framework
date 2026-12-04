use std::io;
use std::path::Path;

/// Parses a `.env` file's contents into its assignments, in order.
///
/// # Errors
///
/// Returns an error for a syntax mistake. The error names the line number and the variable, but
/// never includes the line's text, which may hold secrets.
pub fn parse(contents: &str) -> Result<Vec<(String, String)>, String> {
    // dotenvy skips the byte order mark only when loading, not when iterating...
    let contents = contents.strip_prefix('\u{feff}').unwrap_or(contents);

    dotenvy::from_read_iter(contents.as_bytes())
        .collect::<Result<_, _>>()
        .map_err(|error| match error {
            dotenvy::Error::LineParse(text, _) => invalid_line(contents, &text),
            error => error.to_string(),
        })
}

fn invalid_line(contents: &str, text: &str) -> String {
    let Some(at) = contents.find(text) else {
        return "a line is invalid".to_owned();
    };
    let start = contents[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let number = contents[..start].matches('\n').count() + 1;
    let line = contents[start..].lines().next().unwrap_or_default().trim_start();
    let name = line.find('=').and_then(|equals| {
        let assignment = &line[..=equals];
        dotenvy::from_read_iter(assignment.as_bytes()).next()?.ok()
    });

    match name {
        Some((name, _)) => format!("line {number} (`{name}`) is invalid"),
        None => format!("line {number} is invalid"),
    }
}

/// Splits a `.env` file's contents into its raw entries, in order, without parsing their values.
///
/// An entry is one line, or several when a double-quoted value spans lines. Comments and blank
/// lines are skipped. Values stay as written: quotes, `#`, and `${...}` are kept, so `env:encrypt`
/// stores each entry exactly as the file holds it.
pub fn entries(contents: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut multiline: Vec<&str> = Vec::new();

    for line in contents.split("\r\n").flat_map(|line| line.split(['\r', '\n'])) {
        if multiline.is_empty() && starts_multiline(line) {
            multiline.push(line);
            continue;
        }

        if !multiline.is_empty() {
            multiline.push(line);
            if unescaped_quotes(line) >= 1 {
                entries.push(multiline.join("\n"));
                multiline.clear();
            }
            continue;
        }

        // Only ASCII whitespace and NUL are blank in Laravel's encrypted environment format, so a
        // line that starts with a non-breaking space is still an entry.
        let trimmed = line.trim_matches([' ', '\n', '\r', '\t', '\0', '\x0B']);
        if !trimmed.is_empty() && !trimmed.starts_with('#') {
            entries.push(line.to_owned());
        }
    }

    if !multiline.is_empty() {
        entries.push(multiline.join("\n"));
    }

    entries
}

fn starts_multiline(line: &str) -> bool {
    let Some(quote) = line.find("=\"") else {
        return false;
    };

    !line.find('#').is_some_and(|hash| hash < quote) && unescaped_quotes(line) <= 1
}

fn unescaped_quotes(line: &str) -> usize {
    let line = line.replace("\\\\", "");
    let bytes = line.as_bytes();

    (0..bytes.len())
        .filter(|&at| bytes[at] == b'"' && (at == 0 || bytes[at - 1] != b'\\'))
        .count()
}

pub fn value<'a>(vars: &'a [(String, String)], key: &str) -> Option<&'a str> {
    vars.iter()
        .find_map(|(name, value)| (name == key).then_some(value.as_str()))
}

pub fn assigns(line: &str, key: &str) -> bool {
    matches!(parse(line).as_deref(), Ok([(name, _)]) if name == key)
}

pub fn read(path: &Path) -> Result<Option<Vec<(String, String)>>, String> {
    let contents = match std::fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("`{}` can't be read: {error}", path.display())),
    };

    parse(&contents)
        .map(Some)
        .map_err(|error| format!("`{}`: {error}", path.display()))
}

/// Loads a `.env` file's variables into the process's environment, without replacing variables
/// that are already set. When the file assigns a variable more than once, the first assignment
/// wins, as it does when [`Env`](super::Env) reads `.env`.
///
/// # Safety
///
/// `set_var` is `unsafe` in Rust 2024 because C code on another thread may read the environment
/// without a lock. Call `export` only while no other thread can read or write the environment,
/// such as before the async runtime and the logging thread start.
pub unsafe fn export(vars: &[(String, String)]) {
    for (key, value) in vars {
        if std::env::var_os(key).is_none() {
            // SAFETY: the caller guarantees no other thread reads or writes the environment.
            unsafe { std::env::set_var(key, value) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_dotenvy_accepts() {
        let vars = parse("\u{feff}APP_NAME=Laravel\nexport APP_KEY=one\n  APP_KEY = two\n# APP_KEY=three\n").unwrap();

        assert_eq!(value(&vars, "APP_NAME"), Some("Laravel"));
        assert_eq!(value(&vars, "APP_KEY"), Some("one"));
    }

    #[test]
    fn lines_assign_variables_however_theyre_written() {
        for line in [
            "APP_KEY=",
            "export APP_KEY=base64:x",
            "APP_KEY = \"x\"",
            "\u{feff}APP_KEY=x",
        ] {
            assert!(assigns(line, "APP_KEY"), "{line}");
        }
        for line in ["# APP_KEY=x", "APP_KEYS=x", "APP_NAME=APP_KEY", ""] {
            assert!(!assigns(line, "APP_KEY"), "{line}");
        }
    }

    #[test]
    fn mistakes_name_the_line_and_variable_without_the_values() {
        for (contents, expected) in [
            (
                "APP_NAME=Laravel\nMAIL_PASSWORD=hunter2 secret\nAPP_KEY=base64:secret\n",
                "line 2 (`MAIL_PASSWORD`) is invalid",
            ),
            (
                "APP_NAME=Laravel\n\nexport APP_KEY=\"base64:secret\nDB_PASSWORD=secret\n",
                "line 3 (`APP_KEY`) is invalid",
            ),
        ] {
            let message = parse(contents).unwrap_err();

            assert!(message.contains(expected), "{message}");
            assert!(!message.contains("secret"), "{message}");
        }
    }

    #[test]
    fn malformed_assignments_do_not_print_the_line_as_a_variable_name() {
        for line in ["MAIL_PASSWORD sesame", "MAIL_PASSWORD sesame=tail"] {
            assert_eq!(parse(line).unwrap_err(), "line 1 is invalid");
        }
    }

    #[test]
    fn entries_keep_each_assignment_as_written() {
        let contents = "ASSERTVAR1=val1\n\nASSERTVAR2=\"\"\nASSERTVAR3=\"val3   \"\nASSERTVAR4=\"0\" # empty looking value\n\
            ASSERTVAR5=\"#foo\"\nASSERTVAR6=\"val1\nval2\"\nASSERTVAR7=\"\nval3\" #\nASSERTVAR8=\"val3\n\"\nASSERTVAR9=\"\n\n\"\n";

        assert_eq!(
            entries(contents),
            [
                "ASSERTVAR1=val1",
                "ASSERTVAR2=\"\"",
                "ASSERTVAR3=\"val3   \"",
                "ASSERTVAR4=\"0\" # empty looking value",
                "ASSERTVAR5=\"#foo\"",
                "ASSERTVAR6=\"val1\nval2\"",
                "ASSERTVAR7=\"\nval3\" #",
                "ASSERTVAR8=\"val3\n\"",
                "ASSERTVAR9=\"\n\n\"",
            ]
        );
    }

    #[test]
    fn entries_end_a_multiline_value_at_its_first_unescaped_quote() {
        let contents = "TEST=\"test\n     test\\\"test\\\"\n     test\"\n\nTEST_ND=\"test\\ntest\"\nTEST_NS='test\\ntest'\n\n\
            TEST_EQD=\"https://vision.googleapis.com/v1/images:annotate?key=\"\n\
            TEST_EQS='https://vision.googleapis.com/v1/images:annotate?key='\n\n\
            BASE64_ENCODED_MULTILINE=\"qS1zCzMVVUJWQShokv6YVYi+ruKSC/bHV7GmEiyVkLaBWJHNVHCHsgTksEBsy8wJ\n\
            uwycAvR07ZyOJJed4XTRMKnKp1/v+6UATpWzkIjZXytK+pD+XlZimUHTx3uiDcmU\n\
            jhQX1wWSxHDqrSWxeIJiTD+BuUyId8FzmXQ3TcBydJ474tmOU2F492ubk3LAiZ18\n\
            mhiRGoshXAOSbS/P3+RZi4bDeNE/No4=\"\n";

        assert_eq!(
            entries(contents),
            [
                "TEST=\"test\n     test\\\"test\\\"\n     test\"",
                "TEST_ND=\"test\\ntest\"",
                "TEST_NS='test\\ntest'",
                "TEST_EQD=\"https://vision.googleapis.com/v1/images:annotate?key=\"",
                "TEST_EQS='https://vision.googleapis.com/v1/images:annotate?key='",
                "BASE64_ENCODED_MULTILINE=\"qS1zCzMVVUJWQShokv6YVYi+ruKSC/bHV7GmEiyVkLaBWJHNVHCHsgTksEBsy8wJ\n\
                 uwycAvR07ZyOJJed4XTRMKnKp1/v+6UATpWzkIjZXytK+pD+XlZimUHTx3uiDcmU\n\
                 jhQX1wWSxHDqrSWxeIJiTD+BuUyId8FzmXQ3TcBydJ474tmOU2F492ubk3LAiZ18\n\
                 mhiRGoshXAOSbS/P3+RZi4bDeNE/No4=\"",
            ]
        );
    }

    #[test]
    fn entries_keep_special_characters_and_inline_comments_raw() {
        let contents = "#!/usr/bin/env bash\r\n\
            HASH=value # trailing comment\r\n\
            QUOTED_HASH=\"a # b\"\r\
            # COMMENTED=\"not a multiline start\n\
            AFTER_HASH=x#y=\"z\n\
            PERCENT=100%%PATH%\n\
            DOLLAR=$HOME${APP_NAME}$(whoami)`id`\n\
            SHELL=';|&<>*?!~^'\n\
            BACKSLASH=C:\\path\\\\\n\
            UNICODE=\"é ü 中文 🦀\"\n\
            \t# indented comment\n\
            \u{a0}# NBSP=kept\n\
            \0\n";

        assert_eq!(
            entries(contents),
            [
                "HASH=value # trailing comment",
                "QUOTED_HASH=\"a # b\"",
                "AFTER_HASH=x#y=\"z",
                "PERCENT=100%%PATH%",
                "DOLLAR=$HOME${APP_NAME}$(whoami)`id`",
                "SHELL=';|&<>*?!~^'",
                "BACKSLASH=C:\\path\\\\",
                "UNICODE=\"é ü 中文 🦀\"",
                "\u{a0}# NBSP=kept",
            ]
        );
    }

    #[test]
    fn entries_keep_an_unterminated_multiline_value() {
        assert_eq!(entries("A=\"oops\nB=keep"), ["A=\"oops\nB=keep"]);
    }

    #[test]
    fn missing_files_are_fine() {
        assert!(matches!(read(Path::new("/nonexistent/.env")), Ok(None)));
    }
}
