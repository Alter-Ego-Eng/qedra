//! The words the parser compiled from the model's printing grammar reads
//! (step 56b): the classes of words the reader ([`super::model_reading`])
//! knows, how each may be tested, and the rules the grammar may leave to
//! the model's parser. The self cartridge compiles the grammar with these
//! tables.

/// The classes of words the reader knows, in the order of their numbers
/// ([`class`]).
pub const CLASSES: &[&str] = &[
    "TUML_UPPER",
    "TUML_LOWER",
    "TUML_QUOTED",
    "TUML_DESCRIPTION",
    "TUML_UNIT",
    "TUML_CODE_OPERATION",
    "TUML_NO_STATES",
    "TUML_LAST",
    "TUML_NAME",
    "TUML_NAME_SHORT",
    "TUML_SHORT",
    "TUML_WORDS",
    "TUML_WORDS_SHORT",
    "TUML_EACH",
    "TUML_ARTICLE",
    "TUML_SMALL_ARTICLE",
    "TUML_A_CLASS",
    "TUML_QUOTED_WORDS",
    "TUML_REQUIREMENT_NAME",
    "TUML_STRING",
    "TUML_CODE_TYPE",
    "TUML_PLACE",
    "TUML_VERSION",
    "TUML_LENGTH",
    "TUML_NUMBER",
    "TUML_INTEGER",
    "TUML_DURATION",
    "TUML_TRACE",
];

/// The classes of one word, which a decision may test past the next word,
/// and one of several that the reader tests from its first word on
/// (`TUML_CODE_OPERATION`: words, then `is`).
pub const AHEAD: &[&str] = &[
    "TUML_UPPER",
    "TUML_LOWER",
    "TUML_QUOTED",
    "TUML_DESCRIPTION",
    "TUML_UNIT",
    "TUML_CODE_OPERATION",
];

/// The classes read as names of several words, which end where the grammar
/// says.
pub const NAMES: &[&str] = &[
    "TUML_LOWER",
    "TUML_NAME",
    "TUML_NAME_SHORT",
    "TUML_SHORT",
    "TUML_WORDS",
    "TUML_WORDS_SHORT",
];

/// The classes read whose value is not kept.
pub const NO_VALUE: &[&str] = &["TUML_ARTICLE", "TUML_SMALL_ARTICLE", "TUML_NO_STATES"];

/// The classes tested as the words, or other classes, they are made of.
pub const MADE_OF: &[(&str, &[&str])] = &[
    ("TUML_ARTICLE", &["\"A\"", "\"An\""]),
    ("TUML_SMALL_ARTICLE", &["\"a\"", "\"an\""]),
    ("TUML_A_CLASS", &["\"a\" TUML_UPPER", "\"an\" TUML_UPPER"]),
    ("TUML_LAST", &["TUML_UPPER"]),
    ("TUML_NAME", &["TUML_LOWER"]),
    ("TUML_NAME_SHORT", &["TUML_LOWER"]),
    ("TUML_SHORT", &["TUML_LOWER"]),
    ("TUML_WORDS", &["TUML_LOWER"]),
    ("TUML_WORDS_SHORT", &["TUML_LOWER"]),
    ("TUML_EACH", &["TUML_LOWER"]),
    ("TUML_QUOTED_WORDS", &["TUML_QUOTED"]),
    ("TUML_REQUIREMENT_NAME", &["TUML_QUOTED"]),
    ("TUML_STRING", &["TUML_QUOTED"]),
    ("TUML_CODE_TYPE", &["TUML_UPPER", "TUML_QUOTED"]),
];

/// The number of each class tested, as a compiled parser names it.
pub(crate) mod class {
    pub const TUML_UPPER: usize = 0;
    pub const TUML_LOWER: usize = 1;
    pub const TUML_QUOTED: usize = 2;
    pub const TUML_DESCRIPTION: usize = 3;
    pub const TUML_UNIT: usize = 4;
    pub const TUML_CODE_OPERATION: usize = 5;
    pub const TUML_NO_STATES: usize = 6;
}

/// The rules the grammar may leave to the model's parser: what the self
/// cartridge checks the grammar's `? parsed ?` against.
pub const PARSED: &[&str] = &[
    "uses_list",
    "format_length",
    "pattern",
    "attribute_type",
    "participant_type",
    "factor",
    "value",
    "condition",
    "value_type",
    "list_type",
    "result_type",
    "kind_test",
    "case_condition",
    "slot_values",
    "example_values",
    "reading_words",
    "set_value",
    "call",
    "order_key",
];
