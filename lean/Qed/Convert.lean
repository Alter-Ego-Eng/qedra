/-
Conversions of units (`the width in millimetres`): the canonical IR keeps
each as `Convert` with its factor, which the unit gate checks
(`Qed.UnitGate.convertOk`) and every other part of the gate reads as the
value times the factor. The generators read the value times the factor
(`qed_model::units::expand`); `expand` writes the same, so `qed-check
--expand` and `qed ir expand` agree.
-/
import QedJson

namespace Qed.Convert
open QedJson

/-- Every `{"Convert": {factor, unit, value}}` replaced by
`{"Binary": {"lhs": value, "op": "Mul", "rhs": {"IntLit": {"value": factor}}}}`,
or by the value alone when the factor is one (a number written with its
unit, `1.8 square metres`). -/
partial def expand : Json → Json
  | .obj kvs =>
    let kvs : Array (String × Json) := kvs.map fun (k, v) => (k, expand v)
    match kvs.toList with
    | [("Convert", Json.obj inner)] =>
      let get (k : String) := (inner.toList.find? (·.1 == k)).map (·.2)
      match get "value", get "factor" with
      | some v, some (Json.num 1) => v
      | some v, some f =>
        Json.obj #[("Binary", Json.obj #[("lhs", v), ("op", Json.str "Mul"),
          ("rhs", Json.obj #[("IntLit", Json.obj #[("value", f)])])])]
      | _, _ => .obj kvs
    | _ => .obj kvs
  | .arr items => .arr (items.map expand)
  | j => j

end Qed.Convert
