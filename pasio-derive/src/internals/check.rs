use crate::internals::ast::{Container, Data, Field, Style};
use crate::internals::attr::{Identifier, TagType};
use crate::internals::{ungroup, Ctxt, Derive};
use syn::{Member, Type};

/// Cross-cutting checks that require looking at more than a single attrs
/// object. Simpler checks should happen when parsing and building the attrs.
pub fn check(cx: &Ctxt, cont: &mut Container, derive: Derive) {
  check_flatten(cx, cont);
  check_from_and_try_from(cx, cont);
}

/// Flattening has some restrictions we can test.
fn check_flatten(cx: &Ctxt, cont: &Container) {
  match &cont.data {
    Data::Enum(variants) => {
      for variant in variants {
        for field in &variant.fields {
          check_flatten_field(cx, variant.style, field);
        }
      }
    }
    Data::Struct(style, fields) => {
      for field in fields {
        check_flatten_field(cx, *style, field);
      }
    }
  }
}

fn check_flatten_field(cx: &Ctxt, style: Style, field: &Field) {
  if !field.attrs.flatten() {
    return;
  }
  match style {
    Style::Tuple => {
      cx.error_spanned_by(
        field.original,
        "#[pasio(flatten)] cannot be used on tuple structs",
      );
    }
    Style::Newtype => {
      cx.error_spanned_by(
        field.original,
        "#[pasio(flatten)] cannot be used on newtype structs",
      );
    }
    _ => {}
  }
}

fn member_message(member: &Member) -> String {
  match member {
    Member::Named(ident) => format!("`{}`", ident),
    Member::Unnamed(i) => format!("#{}", i.index),
  }
}

fn allow_transparent(field: &Field, derive: Derive) -> bool {
  if let Type::Path(ty) = ungroup(field.ty) {
    if let Some(seg) = ty.path.segments.last() {
      if seg.ident == "PhantomData" {
        return false;
      }
    }
  }

  match derive {
    Derive::Encode => !field.attrs.skip_serializing(),
    Derive::Decode => !field.attrs.skip_deserializing() && field.attrs.default().is_none(),
  }
}

fn check_from_and_try_from(cx: &Ctxt, cont: &mut Container) {
  if cont.attrs.type_from().is_some() && cont.attrs.type_try_from().is_some() {
    cx.error_spanned_by(
      cont.original,
      "#[serde(from = \"...\")] and #[serde(try_from = \"...\")] conflict with each other",
    );
  }
}
