use anyhow::{bail, Error};
use quote::quote;
use syn::{Attribute, Ident, Lit, LitBool, Meta, MetaList, MetaNameValue, NestedMeta};


#[derive(Clone)]
pub enum Element {
  /// A primitive element.
  Primitive(primitive::Element),
  /// A composite element.
  Composite(composite::Element),
  /// A constructed element.
  Constructed(constructed::Element),
}

impl Element {
  /// Creates a new `Element` from an iterator of field attributes in a struct.
  pub fn new(attrs: Vec<Attribute>, inferred_bit: Option<u32>) -> Result<Option<Field>, Error> {
    let attrs = pasio_attrs(attrs);

    let elem = if let Some(elem) = primitive::Element::new(&attrs, inferred_bit)? {
      Element::Primitive(elem)
    } else if let Some(elem) = composite::Element::new(&attrs, inferred_bit)? {
      Element::Composite(elem)
    } else if let Some(elem) = constructed::Element::new(&attrs, inferred_bit)? {
      Element::Constructed(elem)
    } else {
      bail!("could not determine element type");
    };

    Ok(Some(elem))
  }

  pub fn bit(&self) -> u32 {
    match *self {
      Element::Primitive(ref primitive) => primitive.bit,
      Element::Composite(ref composite) => composite.bit,
      Element::Constructed(ref constructed) => constructed.bit,
    }
  }

  pub fn encode(&self, ident: TokenStream) -> TokenStream {
    match *self {
      Field::Primitive(ref primitive) => primitive.encode(ident),
      Field::Composite(ref composite) => composite.encode(ident),
      Field::Constructed(ref constructed) => constructed.encode(ident),
    }
  }

  pub fn merge(&self, ident: TokenStream) -> TokenStream {
    match *self {
      Field::Primitive(ref primitive) => primitive.merge(ident),
      Field::Composite(ref composite) => composite.merge(ident),
      Field::Constructed(ref constructed) => constructed.merge(ident),
    }
  }

  pub fn encoded_len(&self, ident: TokenStream) -> TokenStream {
    match *self {
      Field::Primitive(ref primitive) => primitive.encoded_len(ident),
      Field::Composite(ref composite) => composite.encoded_len(ident),
      Field::Constructed(ref constructed) => constructed.encoded_len(ident),
    }
  }

  pub fn clear(&self, ident: TokenStream) -> TokenStream {
    match *self {
      Field::Primitive(ref primitive) => primitive.clear(ident),
      Field::Composite(ref composite) => composite.clear(ident),
      Field::Constructed(ref constructed) => constructed.clear(ident),
    }
  }

  pub fn default(&self) -> TokenStream {
    match *self {
      Field::Primitive(ref primitive) => primitive.default(),
      _ => quote!(::core::default::Default::default()),
    }
  }

  pub fn debug(&self, ident: TokenStream) -> TokenStream {
    match *self {
      Field::Primitive(ref primitive) => {
        let wrapper = primitive.debug(quote!(PrimitiveWrapper));
        quote! {
          {
            #wrapper
            PrimitiveWrapper(&#ident);
          }
        }
      }
      _ => quote!(&#ident),
    }
  }

  pub fn methods(&self, ident: &Ident) -> Option<TokenStream> {
    match *self {
      Field::Scalar(ref scalar) => scalar.methods(ident),
      Field::Map(ref map) => map.methods(ident),
      _ => None,
    }
  }
}


/// Get attribute items associated with the `pasio` list attribute, e.g. `#[pasio(foo, bar="baz")]`.
fn pasio_attrs(attrs: Vec<Attribute>) -> Vec<Meta> {
  attrs
    .iter()
    .flat_map(Attribute::parse_meta)
    .flat_map(|meta| match meta {
      Meta::List(MetaList { path, nested, .. }) => {
        if path.is_ident("pasio") {
          nested.into_iter().collect()
        } else {
          Vec::new()
        }
      },
      _ => Vec::new()
    })
    .flat_map(|attr| -> Result<_, _> {
      match attr {
        NestedMeta::Meta(attr) => Ok(attr),
        NestedMeta::Lit(lit) => bail!("invalid pasio attribute: {:?}", lit),
      }
    })
    .collect()
}

/// Utility method to set an optional context value during parsing.
pub fn set_option<T>(option: &mut Option<T>, value: T, message: &str) -> Result<(), Error> 
where
  T: fmt::Debug,
{
  if let Some(ref existing) = *option {
    bail!("{}: {:?} and {:?}", message, existing, value);
  }
  *option = Some(value);
  Ok(())
}

/// Utility method to set a boolean context value during parsing.
pub fn set_bool(b: &mut bool, message: &str) -> Result<(), Error> {
  if *b {
    bail!("{}", message);
  } else {
    *b = true;
    Ok(())
  }
}

fn bool_attr(key: &str, attr: &Meta) -> Result<Option<bool>, Error> {
  if !attr.path().is_ident(key) {
    return Ok(None)
  }

  match *attr {
    Meta::Path(..) => Ok(Some(true)),
    Meta::List(ref meta_list) => {
      if meta_list.nested.len() == 1 {
        if let NestedMeta::Lit(Lit::Bool(LitBool { value, .. })) = meta_list.nested[0] {
          return Ok(Some(value));
        }
      }
      bail!("invalid {} attribute", key);
    }
    Meta::NameValue(MetaNameValue {
      lit: Lit::Str(ref lit),
      ..
    }) => lit
      .value()
      .parse::<bool>()
      .map_err(Error::from)
      .map(Option::Some),
    Meta::NameValue(MetaNameValue {
      lit: Lit::Bool(LitBool { value, .. }),
      ..
    }) => Ok(Some(value)),
    _ => bail!("invalid {} attribute", key),
  }
}

fn word_attr(key: &str, attr: &Meta) -> bool {
  if let Meta::Path(ref path) = *attr {
    path.is_ident(key)
  } else {
    false
  }
}

pub(super) fn bit_attr(attr: &Meta) -> Result<Option<u32>, Error> {
  if !attr.path().is_ident("bit") {
    return Ok(None)
  }

  match *attr {
    Meta::List(ref meta_list) => {
      if meta_list.nested.len() == 1 {
        if let NestedMeta::Lit(Lit::Int(ref lit)) = meta_list.nested[0] {
          return Ok(Some(lit.base10_parse()?));
        }
      }
      bail!("invalid bit attribute: {:?}", attr);
    }
    Meta::NameValue(ref meta_name_value) => match meta_name_value.lit {
      Lit::Str(ref lit) => lit
        .value()
        .parse::<u32>()
        .map_err(Error::from)
        .map(Option::Some),
      Lit::Int(ref lit) => Ok(Some(lit.base10_parse()?)),
      _ => bail!("invalid tag attribute: {:?}", attr),
    },
    _ => bail!("invalid tag attribute: {:?}", attr)
  }
}
