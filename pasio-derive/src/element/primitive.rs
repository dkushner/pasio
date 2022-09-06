use std::convert::TryFrom;
use std::fmt;

/// A primitive ISO 8583 message field.
pub struct Element {
  pub ty: Ty,
  pub bit: u32,
  pub rep: Representation,
  pub pad: Padding,
  pub enc: Encoding,
  pub pre: Prefix,
}

impl Element {
  pub fn new(attrs: &[Meta], inferred_bit: Option<u32>) -> Result<Option<Field>, Error> {
    let mut ty = None;
    let mut bit = None;
    let mut rep = None;
    let mut pad = None;
    let mut enc = None;
    let mut pre = None;

    let mut unknown_attrs = Vec::new();

    for attr in attrs {
      if let Some(t) = Ty::from_attr(attr)? {
        set_option(&mut ty, t, "duplicate type attributes");
      } else if let Some(b) = bit_attr(attr)? {
        set_option(&mut bit, t, "duplicate bit attributes");
      } else if let Some(r) = rep_attr(attr)? {
        set_option(&mut rep, r, "duplicate rep attributes");
      } else if let Some(p) = pad_attr(attr)? {
        set_option(&mut pad, p, "duplicate pad attributes");
      } else if let Some(e) = enc_attr(attr)? {
        set_option(&mut enc, e, "duplicate enc attributes");
      } else if let Some(p) = pre_attr(attr)? {
        set_option(&mut pre, p, "duplicate pre attributes");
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

    let rep = match rep {
      Some(rep) => rep,
      None => bail!("missing rep attribute"),
    };

    let pad = match pad {
      Some(pad) => pad,
      None => bail!("missing pad attribute"),
    };

    let enc = match enc {
      Some(enc) => enc,
      None => bail!("missing enc attribute"),
    };

    let pre = match pre {
      Some(pre) => pre,
      None => bail!("missing pre attribute"),
    };

    Ok(Some(Field { 
      ty, 
      bit,
      rep,
      pad,
      enc,
      pre
    }))
  }

  pub fn encode(&self, ident: TokenStream) -> TokenStream {
    let module = self.ty.module();
  }
}