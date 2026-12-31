//! Grida's file readers: its current ones, and the JSON one it had until April 2026, which reads the
//! files this network keeps.
#[path = "../../upstream/grida/src/io/generated/mod.rs"]
pub mod generated;
#[path = "../../json/id_converter.rs"]
pub mod id_converter;
#[path = "../../json/io_css.rs"]
pub mod io_css;
#[path = "../../json/io_grida.rs"]
pub mod io_grida;
#[path = "../../upstream/grida/src/io/io_grida_fbs.rs"]
pub mod io_grida_fbs;
#[path = "../../upstream/grida/src/io/io_grida_file.rs"]
pub mod io_grida_file;
#[path = "../../upstream/grida/src/io/vn_json.rs"]
pub mod vn_json;
