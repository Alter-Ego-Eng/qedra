- `qed fmt`, and everything that prints a model, no longer loses values of an instance's list when
  the last one is equal to an earlier one: `- events: "start", "proceed" and "proceed"` was printed
  as `"start" and "proceed"`.
