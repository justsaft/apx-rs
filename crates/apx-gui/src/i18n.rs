//! gettext glue. Message ids are the English UI strings (the same ones the
//! original Python app used), so existing translations keep working.

use std::ffi::CString;
use std::os::raw::c_char;
use std::path::{Path, PathBuf};

pub const DOMAIN: &str = "apx_gui";

extern "C" {
    fn bindtextdomain(domain: *const c_char, directory: *const c_char) -> *mut c_char;
    fn bind_textdomain_codeset(domain: *const c_char, codeset: *const c_char) -> *mut c_char;
    fn textdomain(domain: *const c_char) -> *mut c_char;
}

/// `<prefix>/share/locale` next to the binary when installed in a prefix, else the system one.
fn locale_directory() -> PathBuf {
    let beside_binary = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().and_then(Path::parent).map(|prefix| prefix.join("share/locale")))
        .filter(|directory| directory.join("de").exists() || directory.exists());
    beside_binary.unwrap_or_else(|| PathBuf::from("/usr/share/locale"))
}

pub fn init() {
    let domain = CString::new(DOMAIN).expect("static domain");
    let directory = CString::new(locale_directory().to_string_lossy().into_owned()).unwrap_or_default();
    let codeset = CString::new("UTF-8").expect("static codeset");
    // SAFETY: all pointers are valid NUL-terminated strings that outlive the calls;
    // gettext copies what it needs.
    unsafe {
        bindtextdomain(domain.as_ptr(), directory.as_ptr());
        bind_textdomain_codeset(domain.as_ptr(), codeset.as_ptr());
        textdomain(domain.as_ptr());
    }
}

pub fn tr(message: &str) -> String {
    gtk::glib::dgettext(Some(DOMAIN), message).to_string()
}

/// Translates `message` and fills its `{}` placeholders in order.
pub fn tr_with(message: &str, values: &[&str]) -> String {
    fill(&tr(message), values)
}

fn fill(template: &str, values: &[&str]) -> String {
    let mut pieces = template.split("{}");
    let mut result = pieces.next().unwrap_or_default().to_string();
    for (piece, value) in pieces.zip(values.iter().chain(std::iter::repeat(&""))) {
        result.push_str(value);
        result.push_str(piece);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::fill;

    #[test]
    fn placeholders_are_filled_in_order() {
        assert_eq!(fill("{} subsystem reset", &["dev"]), "dev subsystem reset");
        assert_eq!(fill("{} of {}", &["1", "2"]), "1 of 2");
        assert_eq!(fill("no placeholders", &["x"]), "no placeholders");
        assert_eq!(fill("{} and {}", &["a"]), "a and ");
    }
}
