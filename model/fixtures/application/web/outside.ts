/**
 * What the team gives the page: its components, by the names the model gives
 * them. Another language would be a second entry, `languages`.
 */

import type { Given } from "../../../../generated/web/house_planner/web-app/src/application.ts";
import { houseView } from "./house-view.ts";
import { planView } from "./plan-view.ts";

export const outside: Given = {
  components: { PlanView: planView, HouseView: houseView },
};
