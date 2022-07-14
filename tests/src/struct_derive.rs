use pasio_types::MessageTypeIndicator;

#[derive(Clone, PartialEq, ::pasio::Message)]
struct StandardMessage {
  #[pasio(bit = 1, repr = "n..9", prefix(ascii, len = 2), pad = left(0))]
  pub lvar_string: String,

  #[pasio(bit = 2, repr = "n..10")]
  pub llvar_string: String,
}