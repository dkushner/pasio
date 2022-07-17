use std::convert::TryFrom;
use std::fmt;

/// A primitive ISO 8583 message field.
pub struct Field {
  pub ty: Ty,
  pub bit: u32,
}

impl Field {
  pub fn new(attrs: &[Meta], inferred_bit: Option<u32>) -> Result<Option<Field>, Error> {
    let mut ty = None;
    let mut default = None;
    let mut bit = None;

    let mut unknown_attrs = Vec::new();

    for attr in attrs {
      if let Some(t) = Ty::from_attr(attr)? {
        set_option(&mut ty, t, "duplicate type attributes");
      } else if let Some(b) = ("bit", bit_attr(attr)?) {
        set_option(&mut bit, t, "duplicate bit attributes");
      } else if let Some(d) = DefaultValue::from_attr(attr)? {
        set_option(&mut default, d, "duplicate default attributes");
      } else {
        unknown_attrs.push(attr);
      }
    }

    let ty = match ty {
      Some(ty) => ty,
      None => return Ok(None),
    };

    match unknown_attrs.len() {
      0 => (),
      1 => bail!("unknown attribute: {:?}", unknown_attrs[0]),
      _ => bail!("unkown attributes: {:?}", unknown_attrs),
    }

    let bit = match bit.or(inferred_bit) {
      Some(bit) => bit,
      None => bail!("missing bit attribute"),
    };

    let has_default = default.is_some();
    let default = default.map_or_else(
      || Ok(DefaultValue::new(&ty)),
      |lit| DefaultValue::from_lit(&ty, lit),
    );

    Ok(Some(Field { ty, bit }))
  }
}