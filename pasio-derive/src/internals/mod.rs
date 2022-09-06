pub mod ast;
pub mod attr;

mod case;
mod check;
mod ctxt;
mod receiver;
mod respan;
mod symbol;

pub use self::ctxt::Ctxt;
pub use self::receiver::replace_receiver;

use syn::Type;

#[derive(Copy, Clone)]
pub enum Derive {
  Encode,
  Decode,
}

pub fn ungroup(mut ty: &Type) -> &Type {
  while let Type::Group(group) = ty {
    ty = &group.elem;
  }
  ty
}
