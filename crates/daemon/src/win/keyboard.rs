//! What a keyboard layout can type.

use std::collections::HashMap;

use crate::input::typing::{LayoutName, Stroke};

pub fn compile(names: &[LayoutName]) -> Result<Vec<HashMap<char, Vec<Stroke>>>, String> {
    Ok(names.iter().map(|_| HashMap::new()).collect())
}
