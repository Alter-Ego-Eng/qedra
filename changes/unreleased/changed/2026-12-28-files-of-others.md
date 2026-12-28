- `qed read`, `qed edit`, `read_data` and `edit_data` take files that nobody checked: a record that does not fit
  the rule of its kind is kept as it is written, told as a warning and never edited, where the
  grammar has an alternative that keeps records so; two records with one number are told, and neither is
  chosen. Both made the whole file unread before. New class of words `STEP_STRING`, for the texts of
  STEP files with their escapes ([guide](docs/guide/own-cartridge.md#files-of-others)).
