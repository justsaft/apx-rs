/// Splits a package-manager command such as `apt install -y` into words.
///
/// Understands single quotes, double quotes and backslash escapes so that a
/// definition like `sh -c "apt update && apt upgrade"` keeps its argument
/// together. Unbalanced quotes fall back to plain whitespace splitting, which
/// is what the original apx always did.
pub fn split_command(command: &str) -> Vec<String> {
    parse_quoted(command).unwrap_or_else(|| command.split_whitespace().map(String::from).collect())
}

fn parse_quoted(command: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut chars = command.chars();

    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '\'' => break,
                        other => current.push(other),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => current.push(chars.next()?),
                        other => current.push(other),
                    }
                }
            }
            '\\' => {
                in_word = true;
                current.push(chars.next()?);
            }
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            other => {
                in_word = true;
                current.push(other);
            }
        }
    }

    if in_word {
        words.push(current);
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_on_whitespace() {
        assert_eq!(split_command("apt install -y"), ["apt", "install", "-y"]);
        assert_eq!(split_command("  dnf   remove "), ["dnf", "remove"]);
    }

    #[test]
    fn keeps_quoted_arguments_together() {
        assert_eq!(
            split_command(r#"sh -c "apt update && apt upgrade""#),
            ["sh", "-c", "apt update && apt upgrade"]
        );
        assert_eq!(split_command("echo 'a b' c"), ["echo", "a b", "c"]);
    }

    #[test]
    fn unbalanced_quote_falls_back_to_whitespace() {
        assert_eq!(split_command("echo 'oops"), ["echo", "'oops"]);
    }

    #[test]
    fn empty_command_has_no_words() {
        assert!(split_command("").is_empty());
        assert!(split_command("   ").is_empty());
    }
}
