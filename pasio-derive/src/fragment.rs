use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::token;

pub enum Fragment {
  /// Tokens to be interpreted as an expression.
  Expr(TokenStream),

  /// Tokens that comprise the content of a block.
  Block(TokenStream),
}

macro_rules! quote_expr {
  ($($tt:tt)*) => {
    $crate::fragment::Fragment::Expr(quote!($($tt)*))
  }
}

macro_rules! quote_block {
  ($($tt:tt)*) => {
    $crate::fragment::Fragment::Block(quote!($($tt)*))
  }
}

/// Decorate a fragment as an expression.
pub struct Expr(pub Fragment);

impl ToTokens for Expr {
  fn to_tokens(&self, out: &mut TokenStream) {
    match &self.0 {
      Fragment::Expr(expr) => expr.to_tokens(out),
      Fragment::Block(block) => {
        token::Brace::default().surround(out, |out| block.to_tokens(out));
      }
    }
  }
}

/// Decorate a fragment as the statements of a block.
pub struct Stmts(pub Fragment);

impl ToTokens for Stmts {
  fn to_tokens(&self, out: &mut TokenStream) {
    match &self.0 {
      Fragment::Expr(expr) => expr.to_tokens(out),
      Fragment::Block(block) => block.to_tokens(out),
    }
  }
}

/// Decorate a fragment as value part of a `match` expression.
pub struct Match(pub Fragment);

impl ToTokens for Match {
  fn to_tokens(&self, out: &mut TokenStream) {
    match &self.0 {
      Fragment::Expr(expr) => {
        expr.to_tokens(out);
        <Token![,]>::default().to_tokens(out);
      }
      Fragment::Block(block) => {
        token::Brace::default().surround(out, |out| block.to_tokens(out));
      }
    }
  }
}

impl AsRef<TokenStream> for Fragment {
  fn as_ref(&self) -> &TokenStream {
    match self {
      Fragment::Expr(expr) => expr,
      Fragment::Block(block) => block,
    }
  }
}
