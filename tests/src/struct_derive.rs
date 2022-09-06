use pasio_types::MessageTypeIndicator;

#[derive(Clone, PartialEq, ::pasio::Message)]
struct StandardMessage {
    #[pasio(bit = 1, rep = "n..9")]
    pub lvar_string: String,

    #[pasio(bit = 2, rep = "n..10")]
    pub llvar_string: String,
}
