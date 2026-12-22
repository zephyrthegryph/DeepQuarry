
/*
 * lbnesquik - Github
 * Provided massive components of this. Polaris PR #5720.
 */

//This is for the round end stats system.

//roundstat is used for easy finding of the variables, if you ever want to delete all of this,
//just search roundstat and you'll find everywhere this thing reaches into.
//It used to be bazinga but it only fly with microwaves.

GLOBAL_VAR_INIT(cans_opened_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(lights_switched_on_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(turbo_lift_floors_moved_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(lost_limbs_shift_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(seed_planted_shift_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(step_taken_shift_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(destroyed_research_items_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(items_sold_shift_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(disposals_flush_shift_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(rocks_drilled_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(mech_destroyed_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(prey_eaten_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(prey_absorbed_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(prey_digested_roundstat, 0) //: num|null
GLOBAL_VAR_INIT(items_digested_roundstat, 0) //: num|null
GLOBAL_LIST_EMPTY(security_printer_tickets) //: list(text)
GLOBAL_LIST_EMPTY(refined_chems_sold) //: list(text = list(text = num))
