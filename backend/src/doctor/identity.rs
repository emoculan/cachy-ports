//! Local machine identity read from kernel hostname and sysfs DMI/devicetree.

use std::ffi::CStr;
use std::fs;
use std::io::Read;
use std::path::Path;

use serde::Serialize;

use crate::util::clean_display;

const MAX_FIELD: usize = 63;
const JUNK_MODELS: &[&str] = &[
    "to be filled by o.e.m.",
    "default string",
    "system product name",
    "none",
    "unknown",
];

#[derive(Clone, Debug, Serialize)]
pub struct Identity {
    pub hostname: String,
    pub model: String,
    pub manufacturer: String,
    pub label: String,
}

impl Identity {
    pub fn empty() -> Self {
        Self {
            hostname: String::new(),
            model: String::new(),
            manufacturer: String::new(),
            label: "This machine".into(),
        }
    }
}

pub fn get_hostname() -> String {
    let mut buf = [0 as libc::c_char; 256];
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr(), buf.len() - 1) };
    if rc != 0 {
        return String::new();
    }
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn read_capped(path: &Path) -> String {
    let Ok(mut file) = fs::File::open(path) else {
        return String::new();
    };
    let mut buf = [0u8; 128];
    let Ok(n) = file.read(&mut buf) else {
        return String::new();
    };
    let text = String::from_utf8_lossy(&buf[..n]);
    clean_display(&text, MAX_FIELD)
}

pub fn computer_identity(sys_root: &Path) -> Identity {
    let dmi = sys_root.join("class/dmi/id");
    let mut model = read_capped(&dmi.join("product_name"));
    if JUNK_MODELS.contains(&model.to_ascii_lowercase().as_str()) {
        model.clear();
    }
    if model.is_empty() {
        model = read_capped(&sys_root.join("firmware/devicetree/base/model"));
    }
    let hostname = clean_display(&get_hostname(), MAX_FIELD);
    let manufacturer = read_capped(&dmi.join("sys_vendor"));
    let label = if !hostname.is_empty() {
        hostname.clone()
    } else if !model.is_empty() {
        model.clone()
    } else {
        "This machine".to_string()
    };
    Identity {
        hostname,
        model,
        manufacturer,
        label,
    }
}
