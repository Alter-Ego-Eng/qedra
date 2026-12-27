- Who may change what ([guide](docs/guide/ownership.md), roadmap steps 61f and 63d): a project says in a
  model, `owners.tuml`, who answers for which part of its models and what a change needs: one
  approval, two, or a person's, by kind of change. `qed may` says whether a change is accepted, or
  whose approval it lacks and why; `qed propose` and `qed approve` keep who and why beside it, for
  exactly that change. `qed apply` warns or refuses, `qed change` ends with a patch that waits (exit
  status 4), agents have the tool `may`, and a recipe for GitHub reads its reviews. Without a policy
  nothing changes.
