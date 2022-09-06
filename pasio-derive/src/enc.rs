use proc_macro2::{Span, TokenStream};
use syn::spanned::Spanned;
use syn::{self, Ident, Index, Member};

use crate::bound;
use crate::dummy;
use crate::fragment::{Fragment, Match, Stmts};
use crate::internals::ast::{Container, Data, Field, Style, Variant};
use crate::internals::{attr, replace_receiver, Ctxt, Derive};
use crate::pretend;

pub fn expand_derive_encode(input: &mut syn::DeriveInput) -> Result<TokenStream, Vec<syn::Error>> {
  let ctxt = Ctxt::new();
  let cont = match Container::from_ast(&ctxt, input, Derive::Encode) {
    Some(cont) => cont,
    None => return Err(ctxt.check().unwrap_err()),
  };

  precondition(&ctxt, &cont);
  ctxt.check()?;

  let ident = &cont.ident;
  let params = Parameters::new(&cont);
  let (impl_generics, ty_generics, where_clause) = params.generics.split_for_impl();
  let body = Stmts(encode_body(&cont, &params));
  let pasio = cont.attrs.pasio_path();

  let impl_block = quote! {
    #[automatically_derived]
    impl #impl_generics ::pasio::Message for #ident #ty_generics #where_clause {
      fn encode<_E>(&self, __encoder: _E) -> #pasio::__private::Result<Self, __D::Error>
      where
        __D: #pasio::Encoder,
      {
        #body
      }
    }
  };

  Ok(dummy::wrap_in_const(
    cont.attrs.custom_pasio_path(),
    "ENCODE",
    ident,
    impl_block,
  ))
}

fn precondition(cx: &Ctxt, cont: &Container) {
  match cont.attrs.identifier() {
    attr::Identifier::No => {}
    attr::Identifier::Field => {
      cx.error_spanned_by(cont.original, "field identifiers cannot be encoded");
    }
    attr::Identifier::Variant => {
      cx.error_spanned_by(cont.original, "variant identifiers cannot be encoded");
    }
  }
}

struct Parameters {
  /// Variable holding the value being encoded. Always `self` as we do not
  /// support implementation for remote types currently.
  self_var: Ident,

  /// Path to the type we are implementing for. Will only ever be a single `Ident` because
  /// we do not currently support implementation for remote types.
  this: syn::Path,

  /// Generics list including any explicit and inferred bounds for the implementation.
  generics: syn::Generics,
}

impl Parameters {
  fn new(cont: &Container) -> Self {
    let self_var = Ident::new("self", Span::call_site());
    let this = cont.ident.clone().into();

    let generics = build_generics(cont);

    Parameters {
      self_var,
      this,
      generics,
    }
  }

  /// Type name that will be used in human readable outputs.
  fn type_name(&self) -> String {
    self.this.segments.last().unwrap().ident.to_string()
  }
}

fn build_generics(cont: &Container) -> syn::Generics {
  let generics = bound::without_defaults(cont.generics);

  let generics = bound::with_where_predicates_from_fields(cont, &generics, attr::Field::enc_bound);

  let generics =
    bound::with_where_predicates_from_variants(cont, &generics, attr::Variant::enc_bound);

  match cont.attrs.enc_bound() {
    Some(predicates) => bound::with_where_predicates(&generics, predicates),
    None => bound::with_bound(
      cont,
      &generics,
      needs_encode_bound,
      &parse_quote!(_pasio::Encode),
    ),
  }
}

fn needs_encode_bound(field: &attr::Field, variant: Option<&attr::Variant>) -> bool {
  field.enc_bound().is_none() && variant.map_or(true, |variant| variant.enc_bound().is_none())
}

fn encode_body(cont: &Container, params: &Parameters) -> Fragment {
  match &cont.data {
    Data::Struct(Style::Struct, fields) => encode_struct(params, fields, &cont.attrs),
    _ => panic!("unsupported container type"),
  }
}

fn encode_newtype_struct(params: &Parameters, field: &Field, cattrs: &attr::Container) -> Fragment {
  let type_name = cattrs.name().encode_name();
  let mut field_expr = get_member(
    params,
    field,
    &Member::Unnamed(Index {
      index: 0,
      span: Span::call_site(),
    }),
  );
}
