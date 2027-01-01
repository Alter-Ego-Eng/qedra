- **Scenarios**: `Scenario "a tank that is full takes no more" for a Tank, checking "SRS-1 no overflow":`
  says what happens to one object, step by step (`on fill with 30 as the amount, then it is refused`). The
  gate runs each on the model and refuses a model on which one does not come true, with the step and what
  happens instead (rules `SC.*`). qed's own change loop is now tested by scenarios of its model (step 65h).
