MSG_DEF_SELF(admin/rights_required, "administrator rights required")

GLOBAL_LIST_EMPTY(admin_datums) //: list(text = /datum/admins)
GLOBAL_PROTECT(admin_datums)
GLOBAL_LIST_EMPTY(protected_admins) //: list(text = /datum/admins)
GLOBAL_PROTECT(protected_admins)

GLOBAL_VAR_INIT(href_token, GenerateToken()) //: text|null
GLOBAL_PROTECT(href_token)

/datum/admins
	/// Our ranks (a relation list: ranks live in GLOB.admin_ranks, or in custom_rank). Set with set_ranks().
	var/list/datum/admin_rank/ranks
	/// The client-level click intercept (a relation view); needs to implement InterceptClickOn(user,params,atom).
	var/tmp/datum/click_intercept
	/// Arming a one-shot staff action is valid only for this body.
	var/tmp/mob/target_actor
	/// A per-admin rank duplicated for this holder (change_admin_flags), owned.
	var/datum/admin_rank/custom_rank

	var/target as text|null
	var/name = "nobody's admin datum (no rank)" as text //Makes for better runtimes
	var/tmp/client/owner
	var/fakekey = null as text|null

	var/tmp/datum/marked_datum

	var/admincaster_screen = 0 as num	//See newscaster.dm under machinery for a full description
	var/datum/feed_message/admincaster_feed_message = new /datum/feed_message   //These two will act as holders.
	/// The admin newscaster's working channel: a picked network channel (a relation view), or while
	/// none is picked its own scratch channel (admincaster_feed_channel() reads either).
	var/tmp/datum/feed_channel/admincaster_feed_channel
	var/datum/feed_channel/admincaster_scratch_channel = new /datum/feed_channel
	var/admincaster_signature as text|null // What you'll sign the newsfeeds as
	/// Tracked mirrors of whether the channel and the Wanted draft can be sent (a requirement cannot read the draft or the network); admincaster_resync() sets them after every change.
	var/admincaster_channel_ready = FALSE as num
	var/admincaster_wanted_ready = FALSE as num

	/// Code security critcal token used for authorizing href topic calls
	var/href_token as text|null

	/// Link from the database pointing to the admin's feedback forum
	var/fetched_feedback_link //: text|null
	/// The io_job job fetching fetched_feedback_link, while one is in flight.
	var/feedback_link_pending = 0 as num //: int

	var/deadmined as num|null

	var/datum/filter_editor/filteriffic
	var/datum/particle_editor/particle_test
	var/datum/whitelist_editor/whitelist_editor
	var/datum/spawn_menu/spawn_menu
	var/datum/spawnpanel/spawn_panel

	var/datum/access_viewer/access_view_menu

	/// A lazylist of tagged datums, for quick reference with the View Tags verb
	var/list/tagged_datums //: list(/datum)

	var/given_profiling = FALSE as num

CAPABILITIES(/datum/admins)
	ref_one(nameof(click_intercept), /datum)
	ref_one(nameof(target_actor), /mob)
	ref_one(nameof(marked_datum), /datum)
	ref_one(nameof(admincaster_feed_channel), /datum/feed_channel)
	owns_one(nameof(whitelist_editor), /datum/whitelist_editor)
	ref_many(nameof(tagged_datums), /datum)
	extend(TAG_TOPIC, needs(req_topic_ok(), req_topic_token()))
	op("empty_ai_core_latejoin", ai(), needs(req(PROC_REF(empty_ai_core_latejoin_valid), because = MSG(admin/rights_required))), asks(/datum/prompt/choice, fields = list("title" = "Toggle AI Core Latejoin", "question" = "Which core?", "choices" = computed(PROC_REF(empty_ai_core_options)), "timeout" = 0), step = "core"), then(PROC_REF(empty_ai_core_latejoin_chosen)))
	owns_one(nameof(access_view_menu), /datum/access_viewer)
	owns_one(nameof(admincaster_feed_message), /datum/feed_message)
	owns_one(nameof(admincaster_scratch_channel), /datum/feed_channel)
	owns_one(nameof(custom_rank), /datum/admin_rank)
	owns_one(nameof(newscaster_panel), /datum/newscaster_panel)
	owns_one(nameof(permissions_panel), /datum/permissions_panel)
	owns_one(nameof(faxreply), /obj/item/paper/admin)
	owns_one(nameof(filteriffic), /datum/filter_editor)
	owns_one(nameof(particle_test), /datum/particle_editor)
	owns_one(nameof(round_status_panel), /datum/round_status_panel)
	owns_one(nameof(spawn_menu), /datum/spawn_menu)
	owns_one(nameof(spawn_panel), /datum/spawnpanel)
	owns_one(nameof(tgui_game_panel), /datum/game_panel)
	owns_one(nameof(tgui_player_panel), /datum/player_panel)
	owns_one(nameof(verb_browser), /datum/admin_verb_browser)
	op("unbanf", topic("unbanf", arg("unbanf", schema_text(), optional = TRUE)), needs(req_rights(R_BAN)), asks(/datum/prompt/choice/admin_ban_topic, fields = list("question" = computed(PROC_REF(unbanf_question)), "title" = "Confirmation", "choices" = list("Yes", "No")), step = "confirm"), then(PROC_REF(topic_unbanf)))
	op("warn", topic("warn", arg("warn", schema_text(), optional = TRUE)), needs(req_rights(R_MOD|R_ADMIN)), then(PROC_REF(topic_warn)))
	op("unbane", topic("unbane", arg("unbane", schema_text(), optional = TRUE)), needs(req_rights(R_BAN)), asks(/datum/prompt/choice/admin_ban_topic, fields = list("question" = "Temporary Ban?", "title" = "Temporary Ban", "choices" = list("Yes", "No")), step = "temp"), asks(/datum/prompt/number/admin_ban_topic, fields = list("question" = "How long (in minutes)? (Default: 1440)", "title" = "Ban time", "default" = computed(PROC_REF(unbane_default_minutes))), step = "minutes", when_proc = PROC_REF(ban_is_temporary)), asks(/datum/prompt/text/admin_ban_topic, fields = list("question" = "Reason?", "title" = "reason", "default" = computed(PROC_REF(unbane_default_reason))), step = "reason"), then(PROC_REF(topic_unbane)))
	op("jobban2", topic("jobban2", arg("jobban2", schema_ref(/mob), optional = TRUE, among = PROC_REF(topic_registered_mobs))), needs(req_rights(R_BAN)), then(PROC_REF(topic_jobban2)))
	op("jobban3", topic("jobban3", arg("jobban3", schema_text(), optional = TRUE), arg("jobban4", schema_ref(/mob), optional = TRUE)), needs(req(PROC_REF(jobban3_has_rights), because = MSG(admin_topic/jobban_no_rights)), req(PROC_REF(jobban3_mod_allowed), because = MSG(admin_topic/mod_jobban_disabled)), req(PROC_REF(jobban3_has_target), because = MSG(admin_topic/jobban_no_target)), req(PROC_REF(jobban3_target_not_higher), because = MSG(admin_topic/ban_target_outranks)), req(PROC_REF(jobban3_ready), because = MSG(admin_topic/jobban_not_ready))), asks(/datum/prompt/choice/admin_ban_topic, fields = list("question" = "Temporary Ban?", "title" = "Temporary Ban", "choices" = list("Yes", "No", "Cancel")), step = "temp", when_proc = PROC_REF(jobban3_asks_ban)), asks(/datum/prompt/number/admin_ban_topic, fields = list("question" = "How long (in minutes)?", "title" = "Ban time", "default" = 1440), step = "mins", when_proc = PROC_REF(ban_is_temporary)), asks(/datum/prompt/text/admin_ban_topic, fields = list("question" = "Reason?", "title" = "Please State Reason"), step = "reason", when_proc = PROC_REF(ban_needs_reason)), asks(/datum/prompt/choice/admin_ban_topic, fields = list("question" = computed(PROC_REF(jobban3_unban_question)), "title" = "Please Confirm", "choices" = list("Yes", "No")), step = "unjob", when_proc = PROC_REF(jobban3_asks_unban), repeats = proc_value(PROC_REF(jobban3_more_unbans))), then(PROC_REF(topic_jobban3)))
	op("boot2", topic("boot2", arg("boot2", schema_ref(/mob), optional = TRUE)), needs(req(PROC_REF(boot_target_ok), because = MSG(admin_topic/boot_outranked))), asks(/datum/prompt/text/admin_ban_topic, fields = list("question" = "Please enter reason.", "multiline" = TRUE), step = "reason"), then(PROC_REF(topic_boot2)))
	op("removejobban", topic("removejobban", arg("removejobban", schema_text(), optional = TRUE)), needs(req_rights(R_BAN)), asks(/datum/prompt/choice/admin_ban_topic, fields = list("question" = computed(PROC_REF(removejobban_question)), "title" = "Unjobban confirmation", "choices" = list("Yes", "No")), step = "confirm"), then(PROC_REF(topic_removejobban)))
	op("newban", topic("newban", arg("newban", schema_ref(/mob), optional = TRUE)), needs(req(PROC_REF(newban_has_rights), because = MSG(admin_topic/ban_no_rights)), req(PROC_REF(newban_mod_allowed), because = MSG(admin_topic/mod_jobban_disabled)), req(PROC_REF(newban_target_ok), because = MSG(admin_topic/ban_target_admin))), asks(/datum/prompt/choice/admin_ban_topic, fields = list("question" = "Temporary Ban?", "title" = "Temporary Ban", "choices" = list("Yes", "No", "Cancel")), step = "temp"), asks(/datum/prompt/number/admin_ban_topic, fields = list("question" = "How long (in minutes)?", "title" = "Ban time", "default" = 1440), step = "mins", when_proc = PROC_REF(ban_is_temporary)), asks(/datum/prompt/text/admin_ban_topic, fields = list("question" = "Reason?", "title" = "reason", "default" = "Griefer"), step = "reason", when_proc = PROC_REF(ban_needs_reason)), asks(/datum/prompt/choice/admin_ban_topic, fields = list("question" = "IP ban?", "title" = "IP Ban", "choices" = list("Yes", "No", "Cancel")), step = "ip", when_proc = PROC_REF(ban_is_permanent)), then(PROC_REF(topic_newban)))
	op("mute", topic("mute", arg("mute", schema_ref(/mob), optional = TRUE), arg("mute_type", num(), optional = TRUE)), needs(req_rights(R_MOD|R_ADMIN)), then(PROC_REF(topic_mute)))
	op("CentComReply", topic("CentComReply", arg("CentComReply", schema_ref(/mob/living), optional = TRUE)), needs(req(PROC_REF(centcom_reply_possible), because = MSG(admin_topic/centcom_unreachable))), asks(/datum/prompt/text/admin_comms_topic, fields = list("question" = computed(PROC_REF(centcom_reply_question)), "title" = "Outgoing message from CentCom"), step = "message"), then(PROC_REF(topic_centcomreply)))
	op("SyndicateReply", topic("SyndicateReply", arg("SyndicateReply", schema_ref(/mob/living/carbon/human), optional = TRUE)), needs(req(PROC_REF(syndicate_reply_possible), because = MSG(admin_topic/syndicate_unreachable))), asks(/datum/prompt/text/admin_comms_topic, fields = list("question" = computed(PROC_REF(syndicate_reply_question)), "title" = "Outgoing message from a shadowy figure..."), step = "message"), then(PROC_REF(topic_syndicatereply)))
	op("AdminFaxView", topic("AdminFaxView", arg("AdminFaxView", schema_ref(/obj/item), optional = TRUE)), then(PROC_REF(topic_adminfaxview)))
	op("AdminFaxViewPage", topic("AdminFaxViewPage", arg("AdminFaxViewPage", num(), optional = TRUE), arg("paper_bundle", schema_ref(/obj/item/paper_bundle), optional = TRUE)), then(PROC_REF(topic_adminfaxviewpage)))
	op("FaxReply", topic("FaxReply", arg("FaxReply", schema_ref(/mob), optional = TRUE), arg("originfax", schema_ref(/obj/machinery/photocopier/faxmachine), optional = TRUE), arg("replyorigin", schema_text(), optional = TRUE)), then(PROC_REF(topic_faxreply)))
	op("simplemake", topic("simplemake", arg("simplemake", schema_text(), optional = TRUE), arg("mob", schema_ref(/mob), optional = TRUE), arg("species", schema_text(), optional = TRUE)), needs(req_rights(R_SPAWN)), asks(/datum/prompt/choice, fields = list("question" = "Delete old mob?", "title" = "Message", "choices" = list("Yes", "No", "Cancel"), "timeout" = 0, "buttons" = TRUE), step = "delmob"), then(PROC_REF(topic_simplemake)))
	op("turn_monkey", topic(VV_HK_TURN_MONKEY, arg(VV_HK_TURN_MONKEY, schema_ref(/mob/living/carbon/human), optional = TRUE)), needs(req_rights(R_SPAWN)), then(PROC_REF(topic_turn_monkey)))
	op("corgione", topic("corgione", arg("corgione", schema_ref(/mob/living/carbon/human), optional = TRUE)), needs(req_rights(R_SPAWN)), then(PROC_REF(topic_corgione)))
	op("forcespeech", topic("forcespeech", arg("forcespeech", schema_ref(/mob), optional = TRUE)), needs(req_rights(R_FUN)), asks(/datum/prompt/text/admin_force_speech, fields = list("question" = computed(PROC_REF(force_speech_question)), "title" = "Force speech"), step = "speech"), then(PROC_REF(topic_forcespeech)))
	op("sendtoprison", topic("sendtoprison", arg("sendtoprison", schema_ref(/mob), optional = TRUE)), needs(req_rights(R_ADMIN)), asks(/datum/prompt/choice, fields = list("question" = "Send to admin prison for the round?", "title" = "Message", "choices" = list("Yes", "No"), "timeout" = 0, "buttons" = TRUE), step = "confirm"), then(PROC_REF(topic_sendtoprison)))
	op("sendbacktolobby", topic("sendbacktolobby", arg("sendbacktolobby", schema_ref(/mob), optional = TRUE)), needs(req(PROC_REF(lobby_target_observer), because = MSG(admin_topic/lobby_not_ghost)), req(PROC_REF(lobby_target_client), because = MSG(admin_topic/lobby_no_client)), req_rights(R_ADMIN)), asks(/datum/prompt/choice, fields = list("question" = computed(PROC_REF(lobby_question)), "title" = "Message", "choices" = list("Yes", "No"), "timeout" = 0, "buttons" = TRUE), step = "confirm"), then(PROC_REF(topic_sendbacktolobby)))
	op("tdome1", topic("tdome1", arg("tdome1", schema_ref(/mob), optional = TRUE)), needs(req_rights(R_FUN)), asks(/datum/prompt/choice, fields = list("question" = "Confirm?", "title" = "Message", "choices" = list("Yes", "No"), "timeout" = 0, "buttons" = TRUE), step = "confirm"), then(PROC_REF(topic_tdome1)))
	op("tdome2", topic("tdome2", arg("tdome2", schema_ref(/mob), optional = TRUE)), needs(req_rights(R_FUN)), asks(/datum/prompt/choice, fields = list("question" = "Confirm?", "title" = "Message", "choices" = list("Yes", "No"), "timeout" = 0, "buttons" = TRUE), step = "confirm"), then(PROC_REF(topic_tdome2)))
	op("tdomeadmin", topic("tdomeadmin", arg("tdomeadmin", schema_ref(/mob), optional = TRUE)), needs(req_rights(R_FUN)), asks(/datum/prompt/choice, fields = list("question" = "Confirm?", "title" = "Message", "choices" = list("Yes", "No"), "timeout" = 0, "buttons" = TRUE), step = "confirm"), then(PROC_REF(topic_tdomeadmin)))
	op("tdomeobserve", topic("tdomeobserve", arg("tdomeobserve", schema_ref(/mob), optional = TRUE)), needs(req_rights(R_FUN)), asks(/datum/prompt/choice, fields = list("question" = "Confirm?", "title" = "Message", "choices" = list("Yes", "No"), "timeout" = 0, "buttons" = TRUE), step = "confirm"), then(PROC_REF(topic_tdomeobserve)))
	op("revive", topic("revive", arg("revive", schema_ref(/mob/living), optional = TRUE)), needs(req_rights(R_REJUVINATE)), then(PROC_REF(topic_revive)))
	op("turn_ai", topic(VK_HK_TURN_AI, arg(VK_HK_TURN_AI, schema_ref(/mob/living/carbon/human), optional = TRUE)), needs(req_rights(R_SPAWN)), then(PROC_REF(topic_turn_ai)))
	op("turn_alien", topic(VV_HK_TURN_ALIEN, arg(VV_HK_TURN_ALIEN, schema_ref(/mob/living/carbon/human), optional = TRUE)), needs(req_rights(R_SPAWN)), then(PROC_REF(topic_turn_alien)))
	op("turn_robot", topic(VK_HK_TURN_ROBOT, arg(VK_HK_TURN_ROBOT, schema_ref(/mob/living/carbon/human), optional = TRUE)), needs(req_rights(R_SPAWN)), then(PROC_REF(topic_turn_robot)))
	op("makeanimal", topic("makeanimal", arg("makeanimal", schema_ref(/mob), optional = TRUE)), needs(req_rights(R_SPAWN)), then(PROC_REF(topic_makeanimal)))
	op("respawn", topic("respawn", arg("respawn", schema_ref(/client), optional = TRUE)), needs(req_rights(R_SPAWN)), then(PROC_REF(topic_respawn)))
	op("togmutate", topic("togmutate", arg("togmutate", schema_ref(/mob/living/carbon/human), optional = TRUE), arg("block", num(), optional = TRUE)), needs(req_rights(R_SPAWN)), then(PROC_REF(topic_togmutate)))
	op("del_tag", topic("del_tag", arg("del_tag", schema_ref(/datum), optional = TRUE, among = TOPIC_ANY)), needs(req_rights(R_ADMIN)), then(PROC_REF(topic_del_tag)))
	op("mark_datum", topic("mark_datum", arg("mark_datum", schema_ref(/datum), optional = TRUE, among = TOPIC_ANY)), needs(req_rights(R_HOLDER)), then(PROC_REF(topic_mark_datum)))
	op("adminplayeropts", topic("adminplayeropts", arg("adminplayeropts", schema_ref(/mob), optional = TRUE)), then(PROC_REF(topic_adminplayeropts)))
	op("adminplayerobservejump", topic("adminplayerobservejump", arg("adminplayerobservejump", schema_ref(/atom), optional = TRUE)), needs(req_rights(R_MOD|R_ADMIN|R_SERVER)), then(PROC_REF(topic_adminplayerobservejump)))
	op("adminplayerobservefollow", topic("adminplayerobservefollow", arg("adminplayerobservefollow", schema_ref(/atom/movable), optional = TRUE)), needs(req_rights(R_MOD|R_ADMIN|R_SERVER)), then(PROC_REF(topic_adminplayerobservefollow)))
	op("take_question", topic("take_question", arg("take_question", schema_ref(/mob), optional = TRUE)), then(PROC_REF(topic_take_question)))
	op("adminplayerobservecoodjump", topic("adminplayerobservecoodjump", arg("X", num(), optional = TRUE), arg("Y", num(), optional = TRUE), arg("Z", num(), optional = TRUE)), needs(req_rights(R_ADMIN|R_SERVER|R_MOD)), then(PROC_REF(topic_adminplayerobservecoodjump)))
	op("adminmoreinfo", topic("adminmoreinfo", arg("adminmoreinfo", schema_ref(/mob), optional = TRUE)), then(PROC_REF(topic_adminmoreinfo)))
	op("adminspawncookie", topic("adminspawncookie", arg("adminspawncookie", schema_ref(/mob/living/carbon/human), optional = TRUE)), needs(req_rights(R_ADMIN|R_FUN|R_EVENT)), then(PROC_REF(topic_adminspawncookie)))
	op("adminsmite", topic("adminsmite", arg("adminsmite", schema_ref(/mob/living/carbon/human), optional = TRUE)), needs(req_rights(R_ADMIN|R_FUN|R_EVENT)), then(PROC_REF(topic_adminsmite)))
	op("BlueSpaceArtillery", topic("BlueSpaceArtillery", arg("BlueSpaceArtillery", schema_ref(/mob/living), optional = TRUE)), needs(req_rights(R_ADMIN|R_FUN|R_EVENT)), asks(/datum/prompt/choice, fields = list("question" = computed(PROC_REF(artillery_question)), "title" = "Confirm Firing?", "choices" = list("Yes", "No"), "timeout" = 0, "buttons" = TRUE), step = "confirm"), then(PROC_REF(topic_bluespaceartillery)))
	op("jumpto", topic("jumpto", arg("jumpto", schema_ref(/mob), optional = TRUE)), needs(req_rights(R_ADMIN|R_MOD|R_DEBUG|R_EVENT)), then(PROC_REF(topic_jumpto)))
	op("getmob", topic("getmob", arg("getmob", schema_ref(/mob), optional = TRUE)), needs(req(PROC_REF(admin_jump_allowed)), req_rights(R_ADMIN|R_MOD|R_DEBUG|R_EVENT)), asks(/datum/prompt/choice, fields = list("question" = "Confirm?", "title" = "Message", "choices" = list("Yes", "No"), "timeout" = 0, "buttons" = TRUE), step = "confirm"), then(PROC_REF(topic_getmob)))
	op("sendmob", topic("sendmob", arg("sendmob", schema_ref(/mob), optional = TRUE)), needs(req(PROC_REF(admin_jump_allowed)), req_rights(R_ADMIN|R_MOD|R_DEBUG|R_EVENT)), asks(/datum/prompt/choice, fields = list("question" = "Pick an area:", "title" = "Send Mob", "choices" = computed(PROC_REF(area_choices)), "timeout" = 0), step = "area"), then(PROC_REF(topic_sendmob)))
	op("narrateto", topic("narrateto", arg("narrateto", schema_ref(/mob), optional = TRUE)), needs(req_rights(R_ADMIN|R_EVENT|R_FUN)), then(PROC_REF(topic_narrateto)))
	op("subtlemessage", topic("subtlemessage", arg("subtlemessage", schema_ref(/mob), optional = TRUE)), needs(req_rights(R_MOD|R_ADMIN|R_EVENT|R_FUN)), then(PROC_REF(topic_subtlemessage)))
	op("traitor", topic("traitor", arg("traitor", schema_ref(/mob), optional = TRUE)), needs(req_rights(R_ADMIN|R_MOD|R_EVENT)), then(PROC_REF(topic_traitor)))
	op("toglang", topic("toglang", arg("toglang", schema_ref(/mob), optional = TRUE), arg("lang", schema_text(), optional = TRUE)), needs(req_rights(R_SPAWN)), then(PROC_REF(topic_toglang)))
	op("cryoplayer", topic("cryoplayer", arg("cryoplayer", schema_ref(/mob/living/carbon), optional = TRUE)), needs(req_rights(R_ADMIN|R_EVENT)), then(PROC_REF(topic_cryoplayer)))
	op("ac_view_wanted", topic("ac_view_wanted"), then(PROC_REF(topic_ac_view_wanted)))
	op("ac_set_channel_name", topic("ac_set_channel_name"), asks(/datum/prompt/text/admincaster_topic, fields = list("question" = "Provide a Feed Channel Name", "title" = "Network Channel Handler", "encode" = FALSE), step = "answer"), then(PROC_REF(topic_ac_set_channel_name)))
	op("ac_set_channel_lock", topic("ac_set_channel_lock"), then(PROC_REF(topic_ac_set_channel_lock)))
	op("ac_submit_new_channel", topic("ac_submit_new_channel"), needs(req(PROC_REF(ac_channel_ready))), asks(/datum/prompt/choice/admincaster_topic, fields = list("question" = "Please confirm Feed channel creation", "title" = "Network Channel Handler", "choices" = list("Confirm", "Cancel"), "buttons" = TRUE), step = "confirm"), then(PROC_REF(topic_ac_submit_new_channel)))
	op("ac_set_channel_receiving", topic("ac_set_channel_receiving"), asks(/datum/prompt/choice/admincaster_topic, fields = list("question" = "Choose receiving Feed Channel", "title" = "Network Channel Handler", "choices" = computed(PROC_REF(ac_channel_names))), step = "answer"), then(PROC_REF(topic_ac_set_channel_receiving)))
	op("ac_set_new_title", topic("ac_set_new_title"), asks(/datum/prompt/text/admincaster_topic, fields = list("question" = "Enter the Feed title", "title" = "Network Channel Handler"), step = "answer"), then(PROC_REF(topic_ac_set_new_title)))
	op("ac_set_new_message", topic("ac_set_new_message"), asks(/datum/prompt/text/admincaster_topic, fields = list("question" = "Write your Feed story", "title" = "Network Channel Handler", "multiline" = TRUE), step = "answer"), then(PROC_REF(topic_ac_set_new_message)))
	op("ac_submit_new_message", topic("ac_submit_new_message"), then(PROC_REF(topic_ac_submit_new_message)))
	op("ac_create_channel", topic("ac_create_channel"), then(PROC_REF(topic_ac_create_channel)))
	op("ac_create_feed_story", topic("ac_create_feed_story"), then(PROC_REF(topic_ac_create_feed_story)))
	op("ac_menu_censor_story", topic("ac_menu_censor_story"), then(PROC_REF(topic_ac_menu_censor_story)))
	op("ac_menu_censor_channel", topic("ac_menu_censor_channel"), then(PROC_REF(topic_ac_menu_censor_channel)))
	op("ac_menu_wanted", topic("ac_menu_wanted"), then(PROC_REF(topic_ac_menu_wanted)))
	op("ac_set_wanted_name", topic("ac_set_wanted_name"), asks(/datum/prompt/text/admincaster_topic, fields = list("question" = "Provide the name of the Wanted person", "title" = "Network Security Handler"), step = "answer"), then(PROC_REF(topic_ac_set_wanted_name)))
	op("ac_set_wanted_desc", topic("ac_set_wanted_desc"), asks(/datum/prompt/text/admincaster_topic, fields = list("question" = "Provide the a description of the Wanted person and any other details you deem important", "title" = "Network Security Handler"), step = "answer"), then(PROC_REF(topic_ac_set_wanted_desc)))
	op("ac_submit_wanted", topic("ac_submit_wanted", arg("ac_submit_wanted", num(), optional = TRUE)), needs(req(PROC_REF(ac_wanted_ready))), asks(/datum/prompt/choice/admincaster_topic, fields = list("question" = computed(PROC_REF(ac_wanted_question)), "title" = "Network Security Handler", "choices" = list("Confirm", "Cancel"), "buttons" = TRUE), step = "confirm"), then(PROC_REF(topic_ac_submit_wanted)))
	op("ac_cancel_wanted", topic("ac_cancel_wanted"), asks(/datum/prompt/choice/admincaster_topic, fields = list("question" = "Please confirm Wanted Issue removal", "title" = "Network Security Handler", "choices" = list("Confirm", "Cancel"), "buttons" = TRUE), step = "confirm"), then(PROC_REF(topic_ac_cancel_wanted)))
	op("ac_censor_channel_author", topic("ac_censor_channel_author", arg("ac_censor_channel_author", schema_ref(/datum/feed_channel), optional = TRUE)), then(PROC_REF(topic_ac_censor_channel_author)))
	op("ac_censor_channel_story_author", topic("ac_censor_channel_story_author", arg("ac_censor_channel_story_author", schema_ref(/datum/feed_message), optional = TRUE)), then(PROC_REF(topic_ac_censor_channel_story_author)))
	op("ac_censor_channel_story_body", topic("ac_censor_channel_story_body", arg("ac_censor_channel_story_body", schema_ref(/datum/feed_message), optional = TRUE)), then(PROC_REF(topic_ac_censor_channel_story_body)))
	op("ac_pick_d_notice", topic("ac_pick_d_notice", arg("ac_pick_d_notice", schema_ref(/datum/feed_channel), optional = TRUE)), then(PROC_REF(topic_ac_pick_d_notice)))
	op("ac_toggle_d_notice", topic("ac_toggle_d_notice", arg("ac_toggle_d_notice", schema_ref(/datum/feed_channel), optional = TRUE)), then(PROC_REF(topic_ac_toggle_d_notice)))
	op("ac_view", topic("ac_view"), then(PROC_REF(topic_ac_view)))
	op("ac_setScreen", topic("ac_setScreen", arg("ac_setScreen", num(), optional = TRUE)), then(PROC_REF(topic_ac_setscreen)))
	op("ac_show_channel", topic("ac_show_channel", arg("ac_show_channel", schema_ref(/datum/feed_channel), optional = TRUE)), then(PROC_REF(topic_ac_show_channel)))
	op("ac_pick_censor_channel", topic("ac_pick_censor_channel", arg("ac_pick_censor_channel", schema_ref(/datum/feed_channel), optional = TRUE)), then(PROC_REF(topic_ac_pick_censor_channel)))
	op("ac_refresh", topic("ac_refresh"), then(PROC_REF(topic_ac_refresh)))
	op("ac_set_signature", topic("ac_set_signature"), asks(/datum/prompt/text/admincaster_topic, fields = list("question" = "Provide your desired signature", "title" = "Network Identity Handler"), step = "answer"), then(PROC_REF(topic_ac_set_signature)))
	op("ticket", topic("ticket", arg("ticket", schema_ref(/datum/ticket), optional = TRUE), arg("ticket_action", schema_text(), optional = TRUE)), needs(req_rights(R_ADMIN|R_MOD|R_DEBUG|R_EVENT|R_MENTOR)), then(PROC_REF(topic_ticket)))
	op("tickets", topic("tickets", arg("tickets", num(), optional = TRUE)), then(PROC_REF(topic_tickets)))
	op("editrightsbrowser", topic("editrightsbrowser"), needs(req_rights(R_PERMISSIONS)), then(PROC_REF(topic_editrightsbrowser)))
	op("editrightsbrowserranks", topic("editrightsbrowserranks", arg("editrightsaddrank", schema_text(), optional = TRUE), arg("editrightsremoverank", schema_text(), optional = TRUE), arg("editrightseditrank", schema_text(), optional = TRUE)), needs(req_rights(R_PERMISSIONS)), then(PROC_REF(topic_editrightsbrowserranks)))
	op("editrightsbrowserlogging", topic("editrightsbrowserlogging", arg("editrightslogtarget", schema_text(), optional = TRUE), arg("editrightslogactor", schema_text(), optional = TRUE), arg("editrightslogoperation", schema_text(), optional = TRUE), arg("editrightslogpage", schema_text(), optional = TRUE)), needs(req_rights(R_PERMISSIONS)), then(PROC_REF(topic_editrightsbrowserlogging)))
	op("editrightsbrowserhousekeep", topic("editrightsbrowserhousekeep", arg("editrightschange", schema_text(), optional = TRUE), arg("editrightsremove", schema_text(), optional = TRUE), arg("editrightsremoverank", schema_text(), optional = TRUE)), needs(req_rights(R_PERMISSIONS)), then(PROC_REF(topic_editrightsbrowserhousekeep)))
	op("editrights", topic("editrights", arg("editrights", schema_text(), optional = TRUE), arg("key", schema_text(), optional = TRUE)), needs(req_rights(R_PERMISSIONS)), then(PROC_REF(topic_editrights)))
	op("call_shuttle", topic("call_shuttle", arg("call_shuttle", schema_text(), optional = TRUE)), needs(req_rights(R_ADMIN|R_EVENT)), then(PROC_REF(topic_call_shuttle)))
	op("edit_shuttle_time", topic("edit_shuttle_time"), needs(req_rights(R_SERVER)), asks(/datum/prompt/number, fields = list("question" = "Enter new shuttle launch countdown (seconds):", "title" = "Edit Shuttle Launch Time", "default" = computed(PROC_REF(shuttle_launch_default)), "timeout" = 0), step = "launch", when_proc = PROC_REF(shuttle_is_launching)), asks(/datum/prompt/number, fields = list("question" = "Enter new shuttle arrival time (seconds):", "title" = "Edit Shuttle Arrival Time", "default" = computed(PROC_REF(shuttle_arrival_default)), "timeout" = 0), step = "arrive", when_proc = PROC_REF(shuttle_is_arriving)), then(PROC_REF(topic_edit_shuttle_time)))
	op("delay_round_end", topic("delay_round_end"), needs(req_rights(R_SERVER)), then(PROC_REF(topic_delay_round_end)))
	op("c_mode", topic("c_mode"), needs(req_rights(R_ADMIN|R_EVENT), req(PROC_REF(round_not_started))), asks(/datum/prompt/choice/admin_round_mode_topic, fields = list("question" = computed(PROC_REF(c_mode_question)), "title" = "Game Mode", "choices" = computed(PROC_REF(c_mode_labels))), step = "mode"), then(PROC_REF(topic_c_mode)))
	op("c_mode2", topic("c_mode2", arg("c_mode2", schema_text(), optional = TRUE)), then(PROC_REF(topic_c_mode2)))
	op("check_antagonist", topic("check_antagonist"), then(PROC_REF(topic_check_antagonist)))
	op("secretsadmin_check_antagonist", topic("secretsadmin=check_antagonist"), then(PROC_REF(topic_check_antagonist)))
	op("viewruntime", topic("viewruntime", arg("viewruntime", schema_ref(/datum/error_viewer), optional = TRUE), arg("viewruntime_backto", schema_ref(/datum/error_viewer), optional = TRUE), arg("viewruntime_linear", schema_text(), optional = TRUE)), then(PROC_REF(topic_viewruntime)))
	op("adminchecklaws", topic("adminchecklaws"), then(PROC_REF(topic_adminchecklaws)))
	op("spawn_panel", topic("spawn_panel"), then(PROC_REF(topic_spawn_panel)))
	op("populate_inactive_customitems", topic("populate_inactive_customitems"), needs(req_rights(R_ADMIN|R_SERVER)), then(PROC_REF(topic_populate_inactive_customitems)))
	op("vsc", topic("vsc"), needs(req_rights(R_ADMIN|R_SERVER|R_EVENT)), then(PROC_REF(topic_vsc)))
	op("notes", topic("notes", arg("notes", schema_text(), optional = TRUE), arg("ckey", schema_text(), optional = TRUE), arg("mob", schema_ref(/mob), optional = TRUE), arg("index", num(), optional = TRUE)), then(PROC_REF(topic_notes)))
	op("add_player_info_legacy", topic("add_player_info_legacy", arg("add_player_info_legacy", schema_text(64), optional = TRUE)), needs(req_rights(R_ADMIN|R_MOD)), asks(/datum/prompt/text, fields = list("question" = "Add Player Info (Legacy)", "multiline" = TRUE, "timeout" = 0), step = "info"), then(PROC_REF(topic_add_player_info_legacy)))
	op("remove_player_info_legacy", topic("remove_player_info_legacy", arg("remove_player_info_legacy", schema_text(64), optional = TRUE), arg("remove_index", num(), optional = TRUE)), needs(req_rights(R_ADMIN|R_MOD)), then(PROC_REF(topic_remove_player_info_legacy)))
	op("notes_legacy_show", topic("notes_legacy=show", arg("ckey", schema_text(64), optional = TRUE), arg("mob", schema_ref(/mob), optional = TRUE, among = TOPIC_IN_MOBS)), needs(req_rights(R_ADMIN|R_MOD)), then(PROC_REF(topic_notes_legacy_show)))
	op("notes_legacy_list", topic("notes_legacy=list", arg("index", num(), optional = TRUE), arg("filter", schema_text(256), optional = TRUE)), needs(req_rights(R_ADMIN|R_MOD)), then(PROC_REF(topic_notes_legacy_list)))
	op("notes_legacy_filter", topic("notes_legacy=filter"), needs(req_rights(R_ADMIN|R_MOD)), then(PROC_REF(topic_notes_legacy_filter)))
	op("vv_topic_vars", topic_in(VV_ADMIN_TOPIC, "Vars", arg("Vars", schema_ref(list(/datum, /client, /list)), optional = TRUE, among = TOPIC_ANY), arg("special_varname", schema_text(), optional = TRUE)), then(PROC_REF(vv_topic_vars)))
	op("vv_topic_rotate_left", topic_in(VV_ADMIN_TOPIC, "rotatedir=left", arg("rotatedatum", schema_ref(/atom), optional = TRUE, among = TOPIC_ANY)), then(PROC_REF(vv_topic_rotate_left)))
	op("vv_topic_rotate_right", topic_in(VV_ADMIN_TOPIC, "rotatedir=right", arg("rotatedatum", schema_ref(/atom), optional = TRUE, among = TOPIC_ANY)), then(PROC_REF(vv_topic_rotate_right)))
	op("vv_topic_adjust_body", topic_in(VV_ADMIN_TOPIC, "adjustBody", arg("mobToDamage", schema_ref(/mob/living), optional = TRUE, among = TOPIC_IN_MOBS), arg("adjustBody", schema_text(16), optional = TRUE)), then(PROC_REF(vv_topic_adjust_body)))
	op("vv_topic_basic_edit", topic_in(VV_ADMIN_TOPIC, VV_HK_BASIC_EDIT, arg(VV_HK_TARGET, schema_ref(list(/datum, /client)), optional = TRUE, among = TOPIC_ANY), arg(VV_HK_VARNAME, schema_text(), optional = TRUE)), then(PROC_REF(vv_topic_basic_edit)))
	op("vv_topic_basic_change", topic_in(VV_ADMIN_TOPIC, VV_HK_BASIC_CHANGE, arg(VV_HK_TARGET, schema_ref(list(/datum, /client)), optional = TRUE, among = TOPIC_ANY), arg(VV_HK_VARNAME, schema_text(), optional = TRUE)), then(PROC_REF(vv_topic_basic_change)))
	op("vv_topic_basic_massedit", topic_in(VV_ADMIN_TOPIC, VV_HK_BASIC_MASSEDIT, arg(VV_HK_TARGET, schema_ref(list(/datum, /client)), optional = TRUE, among = TOPIC_ANY), arg(VV_HK_VARNAME, schema_text(), optional = TRUE)), then(PROC_REF(vv_topic_basic_massedit)))
	op("vv_topic_expose", topic_in(VV_ADMIN_TOPIC, VV_HK_EXPOSE, arg(VV_HK_TARGET, schema_ref(list(/datum, /client)), optional = TRUE, among = TOPIC_ANY)), needs(req_rights(R_ADMIN)), then(PROC_REF(vv_topic_expose)))
	op("vv_topic_delete", topic_in(VV_ADMIN_TOPIC, VV_HK_DELETE, arg(VV_HK_TARGET, schema_ref(list(/datum, /client)), optional = TRUE, among = TOPIC_ANY)), needs(req_rights(R_DEBUG)), then(PROC_REF(vv_topic_delete)))
	op("vv_topic_mark", topic_in(VV_ADMIN_TOPIC, VV_HK_MARK, arg(VV_HK_TARGET, schema_ref(list(/datum, /client)), optional = TRUE, among = TOPIC_ANY)), then(PROC_REF(vv_topic_mark)))
	op("vv_topic_tag", topic_in(VV_ADMIN_TOPIC, VV_HK_TAG, arg(VV_HK_TARGET, schema_ref(list(/datum, /client)), optional = TRUE, among = TOPIC_ANY)), then(PROC_REF(vv_topic_tag)))
	op("vv_topic_add_behaviour", topic_in(VV_ADMIN_TOPIC, VV_HK_ADDCOMPONENT, arg(VV_HK_TARGET, schema_ref(list(/datum, /client)), optional = TRUE, among = TOPIC_ANY)), needs(req_rights(R_DEBUG)), then(PROC_REF(vv_topic_add_behaviour)))
	op("vv_topic_remove_behaviour", topic_in(VV_ADMIN_TOPIC, VV_HK_REMOVECOMPONENT, arg(VV_HK_TARGET, schema_ref(list(/datum, /client)), optional = TRUE, among = TOPIC_ANY)), needs(req_rights(R_DEBUG)), then(PROC_REF(vv_topic_remove_behaviour)))
	op("vv_topic_mass_remove_behaviour", topic_in(VV_ADMIN_TOPIC, VV_HK_MASS_REMOVECOMPONENT, arg(VV_HK_TARGET, schema_ref(list(/datum, /client)), optional = TRUE, among = TOPIC_ANY)), needs(req_rights(R_DEBUG)), then(PROC_REF(vv_topic_mass_remove_behaviour)))
	op("vv_topic_call_proc", topic_in(VV_ADMIN_TOPIC, VV_HK_CALLPROC, arg(VV_HK_TARGET, schema_ref(list(/datum, /client)), optional = TRUE, among = TOPIC_ANY)), then(PROC_REF(vv_topic_call_proc)))
	op("vv_topic_list_edit", topic_in(VV_ADMIN_TOPIC, VV_HK_LIST_EDIT, arg(VV_HK_TARGET, schema_ref(/list), optional = TRUE, among = TOPIC_ANY), arg(VV_HK_VARNAME, num(), optional = TRUE)), then(PROC_REF(vv_topic_list_edit)))
	op("vv_topic_list_change", topic_in(VV_ADMIN_TOPIC, VV_HK_LIST_CHANGE, arg(VV_HK_TARGET, schema_ref(/list), optional = TRUE, among = TOPIC_ANY), arg(VV_HK_VARNAME, num(), optional = TRUE)), then(PROC_REF(vv_topic_list_change)))
	op("vv_topic_list_remove", topic_in(VV_ADMIN_TOPIC, VV_HK_LIST_REMOVE, arg(VV_HK_TARGET, schema_ref(/list), optional = TRUE, among = TOPIC_ANY), arg(VV_HK_VARNAME, num(), optional = TRUE)), then(PROC_REF(vv_topic_list_remove)))
	op("vv_topic_list_add", topic_in(VV_ADMIN_TOPIC, VV_HK_LIST_ADD, arg(VV_HK_TARGET, schema_ref(/list), optional = TRUE, among = TOPIC_ANY)), then(PROC_REF(vv_topic_list_add)))
	op("vv_topic_list_dupes", topic_in(VV_ADMIN_TOPIC, VV_HK_LIST_ERASE_DUPES, arg(VV_HK_TARGET, schema_ref(/list), optional = TRUE, among = TOPIC_ANY)), then(PROC_REF(vv_topic_list_dupes)))
	op("vv_topic_list_nulls", topic_in(VV_ADMIN_TOPIC, VV_HK_LIST_ERASE_NULLS, arg(VV_HK_TARGET, schema_ref(/list), optional = TRUE, among = TOPIC_ANY)), then(PROC_REF(vv_topic_list_nulls)))
	op("vv_topic_list_length", topic_in(VV_ADMIN_TOPIC, VV_HK_LIST_SET_LENGTH, arg(VV_HK_TARGET, schema_ref(/list), optional = TRUE, among = TOPIC_ANY)), then(PROC_REF(vv_topic_list_length)))
	op("vv_topic_list_shuffle", topic_in(VV_ADMIN_TOPIC, VV_HK_LIST_SHUFFLE, arg(VV_HK_TARGET, schema_ref(/list), optional = TRUE, among = TOPIC_ANY)), then(PROC_REF(vv_topic_list_shuffle)))
	ref_one(nameof(owner))
	ref_many(nameof(ranks))

/datum/admins/New(list/datum/admin_rank/ranks, ckey as text, force_active = FALSE as num, protected)
	if(IsAdminAdvancedProcCall())
		alert_to_permissions_elevation_attempt()
		if (!target) //only del if this is a true creation (and not just a New() proc call), other wise trialmins/coders could abuse this to deadmin other admins
			expire(0)
			CRASH("Admin proc call creation of admin datum")
		return
	if(!ckey)
		expire(0)
		CRASH("Admin datum created without a ckey")
	if(!istype(ranks))
		expire(0)
		CRASH("Admin datum created with invalid ranks: [ranks] ([json_encode(ranks)])")
	target = ckey
	name = "[ckey]'s admin datum ([join_admin_ranks(ranks)])"
	set_ranks(ranks)
	admincaster_signature = "[using_map.company_name] Officer #[rand(0,9)][rand(0,9)][rand(0,9)]"
	href_token = GenerateToken(ckey)
	if(protected)
		GLOB.protected_admins[target] = src // ALLOW(registry): the admin holder tables are keyed by ckey and outlive the client (deadmin, protected admins); clients are not datums, so the ckey is the identity
	activate()

// Refuses deletion from advanced proc calls (permission elevation).
/datum/admins/lifecycle_keep(force as num)
	if(!IsAdminAdvancedProcCall())
		return FALSE
	alert_to_permissions_elevation_attempt()
	return TRUE

/datum/admins/proc/activate() as null
	if(IsAdminAdvancedProcCall())
		alert_to_permissions_elevation_attempt()
		return
	if(GLOB.deadmins)
		GLOB.deadmins -= target
	GLOB.admin_datums[target] = src // ALLOW(registry): the admin holder tables are keyed by ckey and outlive the client (deadmin, protected admins); clients are not datums, so the ckey is the identity
	set_deadmined(FALSE)
	if (GLOB.directory[target])
		associate(GLOB.directory[target]) //find the client for a ckey if they are connected and associate them with us

/datum/admins/proc/deactivate() as null
	if(IsAdminAdvancedProcCall())
		alert_to_permissions_elevation_attempt()
		return
	GLOB.deadmins[target] = src // ALLOW(registry): the admin holder tables are keyed by ckey and outlive the client (deadmin, protected admins); clients are not datums, so the ckey is the identity
	if(GLOB.admin_datums)
		GLOB.admin_datums -= target
	set_deadmined(TRUE)

	var/client/client = owner() || GLOB.directory[target]

	if (!isnull(client))
		disassociate()
		grant(client, granted_verb(/client/proc/readmin), src)

/datum/admins/proc/associate(client/client) as null
	if(IsAdminAdvancedProcCall())
		alert_to_permissions_elevation_attempt()
		return

	if(!istype(client))
		return

	if(client?.ckey != target)
		var/msg = " has attempted to associate with [target]'s admin datum"
		message_admins("[key_name_admin(client)][msg]")
		log_admin("[key_name(client)][msg]")
		return

	if (deadmined)
		activate()

	rel_set(src, nameof(owner), client)
	owner().holder = src
	owner().add_admin_verbs()
	revoke(owner(), granted_verb(/client/proc/readmin), src)
	owner().init_verbs() //re-initialize the verb list
	LAZYOR(GLOB.admins, client)

	try_give_profiling()

/datum/admins/proc/disassociate() as null
	if(IsAdminAdvancedProcCall())
		alert_to_permissions_elevation_attempt()
		return
	if(owner())
		owner().admin_cancel_target()
		var/client/previous_owner = owner()
		if(GLOB.admins)
			GLOB.admins -= previous_owner
		owner().remove_admin_verbs()
		// owner.init_verbs() //re-initialize the verb list
		owner().holder = null
		rel_clear(src, nameof(owner))

/// io_job() callback: caches the admin's feedback link (or that there is none).
/datum/admins/proc/feedback_link_arrived(list/result, error as text) as null
	feedback_link_pending = 0
	if(error)
		log_sql("Error retrieving feedback link for [src]: [error]")
		return
	var/list/rows = result["rows"]
	if(!length(rows))
		fetched_feedback_link = NO_FEEDBACK_LINK
		return
	var/list/row = rows[1]
	fetched_feedback_link = row[1] || NO_FEEDBACK_LINK

/datum/admins/proc/check_for_rights(rights_required as num) as num
	if(rights_required && !(rights_required & rank_flags()))
		return FALSE
	return TRUE

/datum/admins/proc/check_if_greater_rights_than_holder(datum/admins/other) as num
	if(!other)
		return TRUE //they have no rights
	if(rank_flags() == R_EVERYTHING)
		return TRUE //we have all the rights
	if(src == other)
		return TRUE //you always have more rights than yourself
	if(rank_flags() != other.rank_flags())
		if( (rank_flags() & other.rank_flags()) == other.rank_flags() )
			return TRUE //we have all the rights they have and more
	return FALSE

/// Get the rank name of the admin
/datum/admins/proc/rank_names() as text
	return join_admin_ranks(ranks)

/// Get the rank flags of the admin
/datum/admins/proc/rank_flags() as num
	var/combined_flags = NONE

	for (var/datum/admin_rank/rank as anything in ranks)
		combined_flags |= rank.rights

	return combined_flags

/// Get the permissions this admin is allowed to edit on other ranks
/datum/admins/proc/can_edit_rights_flags() as num
	var/combined_flags = NONE

	for (var/datum/admin_rank/rank as anything in ranks)
		combined_flags |= rank.can_edit_rights

	return combined_flags

/datum/admins/proc/try_give_profiling() as null
	if (CONFIG_GET(flag/forbid_admin_profiling))
		return

	if (given_profiling)
		return

	if (!(rank_flags() & R_DEBUG))
		return

	given_profiling = TRUE
	world.SetConfig("APP/admin", owner().ckey, "role=admin")

/datum/admins/vv_edit_var(var_name as text, var_value /*: json|path|/datum|/client|/icon|/file|/proc|/image|/mutable_appearance */)
	return FALSE //nice try trialmin

/**
 * The one admin rights primitive: does `subject` hold at least ONE of `rights`? (rights 0 = "is an admin").
 * It never reads usr and never logs, so it is safe in polling (tgui state), callbacks and prompt flows.
 * Declare rights once at the entry point (ADMIN_VERB, ADMIN_STATE, TOPIC_RIGHTS) instead of re-checking inside.
 */
/proc/admin_can(client/subject, rights as num) as num
	READS_FROM()
	if(subject?.holder)
		return subject.holder.check_for_rights(rights)
	return FALSE

/// The admin holder of a client (null for a player): what the View Variables dispatch hands its VV_ADMIN_TOPIC ops.
/proc/admin_holder_of(client/subject) as /datum/admins
	READS_FROM() // the admin record of a client, not round state
	return subject?.holder

// What the rest of the code reads of a client's admin record, so nothing outside code/modules/admin/holder* reaches into `.holder`
// (the admin-rights ratchet). Each answers for a player too: null, or no rights.

/// The stealth key an admin shows instead of their own (null when none, or for a player).
/proc/admin_fakekey(client/subject) as text
	READS_FROM() // the admin record of a client, not round state
	return subject?.holder?.fakekey

/// Sets (or clears, with null) an admin's stealth key. Nothing for a player.
/proc/admin_set_fakekey(client/subject, key as text) as null
	if(subject?.holder)
		subject.holder.fakekey = key

/// The admin's rank names as text (null for a player).
/proc/admin_rank_names(client/subject) as text
	READS_FROM() // the admin record of a client, not round state
	return subject?.holder?.rank_names()

/// The rights the admin may grant or take when editing others' ranks (NONE for a player).
/proc/admin_editable_rights(client/subject) as num
	READS_FROM() // the admin record of a client, not round state
	return subject?.holder ? subject.holder.can_edit_rights_flags() : NONE

/// The rights of the admin's ranks (NONE for a player).
/proc/admin_rank_flags(client/subject) as num
	READS_FROM() // the admin record of a client, not round state
	return subject?.holder ? subject.holder.rank_flags() : NONE

/// The datum the admin marked (View Variables "Mark Object"), or null.
/proc/admin_marked_datum(client/subject) as /datum
	READS_FROM() // the admin record of a client, not round state
	return subject?.holder?.marked_datum()

/// The admin's href token (the topic CSRF guard), or null for a player.
/proc/admin_href_token(client/subject) as text
	READS_FROM() // the admin record of a client, not round state
	return subject?.holder?.href_token

/**
 * admin_can() that audits a denial: one log line with the key, the entry point and the rights required.
 * Use it where an entry point cannot declare the rights itself (per-action rights inside one UI).
 * `show_msg` also tells the client why.
 */
/proc/admin_require(client/subject, rights as num, entry as text, show_msg = TRUE as num) as num
	if(admin_can(subject, rights))
		return TRUE
	admin_log_denial(subject, entry, rights, show_msg)
	return FALSE

/// The single denial audit line: "ADMIN DENIED: key entry=<entry> requires=<flags>".
/proc/admin_log_denial(client/subject, entry as text, rights as num, show_msg = FALSE as num) as null
	log_admin_private("ADMIN DENIED: [subject ? key_name(subject) : "(no client)"] entry=[entry] requires=[rights2text(rights, " ")]")
	if(show_msg && subject)
		to_chat(subject, span_red("Error: You do not have sufficient rights to do that. You require one of the following flags:[rights2text(rights," ")]."), confidential = TRUE)

/// Alias of admin_can(): whether subject has at least ONE of the rights specified in rights_required.
/proc/check_rights_for(client/subject, rights_required as num) as num
	READS_FROM()
	return admin_can(subject, rights_required)

/// A new admin href token: 64 hex characters hashed from everything the server can offer that an observer cannot reproduce. BYOND has no secure
/// random source, so the token does not rest on one PRNG draw: it hashes a run of 32 draws together with the clock, the tick's load, the
/// server's cpu use and the previous token's hash (a chain), and `salt` (who the token is for). md5 is the hash BYOND has on hand at global init
/// (before rust-g is promised); what protects the token is the unobservable input, not the hash.
/proc/GenerateToken(salt = "" as text) as text
	var/static/last_hash = ""
	var/list/sources /*: list(num|text) */ = list(salt, last_hash, world.realtime, world.timeofday, world.time, world.tick_usage, world.cpu, world.map_cpu)
	for(var/draw in 1 to 32)
		sources += rand(0, 16777215)
	var/joined = sources.Join("|")
	var/token = "[md5("a|[joined]")][md5("b|[joined]|[last_hash]")]"
	last_hash = token
	return token

/// The admin token a link carries: the `viewer`'s own (a client or a mob), the admin the panel is built for. The viewer is required: a link
/// with no admin to show it to carries HREF_TOKEN_PLACEHOLDER (check_grep rejects a call with no argument).
/proc/RawHrefToken(viewer /*: /client|/mob */) as num|text
	var/client/C = viewer
	if(ismob(viewer))
		var/mob/M = viewer
		C = M.client
	return RawHrefTokenFor(C)

/// Resolve the same admin token for an explicitly supplied current client.
/proc/RawHrefTokenFor(client/C) as num|text
	if(!C)
		log_runtime("Attempted to retrieve a HrefToken of an entity with no client.")
		return 0
	var/datum/admins/holder = C.holder
	return holder ? holder.href_token : GLOB.href_token

/// An ordinary synchronous caller supplies its actual actor instead of ambient usr.
/proc/HrefTokenFor(mob/actor) as text
	return "admin_token=[RawHrefTokenFor(actor?.client)]"

/// The token query part of a link built for `viewer` (a client or a mob).
/proc/HrefToken(viewer /*: /client|/mob */) as text
	return "admin_token=[RawHrefToken(viewer)]"

/proc/HrefTokenFormField(viewer) as text
	return "<input type='hidden' name='admin_token' value='[RawHrefToken(viewer)]'>"

/// `text` as delivered to `viewer` (a client or a mob): the HREF_TOKEN_PLACEHOLDER of its links becomes the viewer's own admin token when it has a holder,
/// and is stripped otherwise, so no token ever reaches a player. Every path that sends link text to a client goes through this (the chat system's
/// generate_payload() for to_chat/message_admins, and /datum/tgui_window/send_message() for every tgui panel; browse() has no admin
/// page left that carries a link).
/proc/href_deliver(viewer /*: /client|/mob */, text as text) as text
	if(!istext(text) || !findtext(text, HREF_TOKEN_PLACEHOLDER))
		return text
	var/client/C = viewer
	if(ismob(viewer))
		var/mob/M = viewer
		C = M.client
	return href_fill(C?.holder?.href_token, text)

/// `text` with the HREF_TOKEN_PLACEHOLDER of its links filled with `token` (an admin's own), or stripped when `token` is null (a player).
/proc/href_fill(token as text, text as text) as text
	if(!istext(text) || !findtext(text, HREF_TOKEN_PLACEHOLDER))
		return text
	if(token)
		return replacetext(text, HREF_TOKEN_PLACEHOLDER, "admin_token=[token]")
	text = replacetext(text, ";[HREF_TOKEN_PLACEHOLDER];", ";")
	text = replacetext(text, "[HREF_TOKEN_PLACEHOLDER];", "")
	text = replacetext(text, ";[HREF_TOKEN_PLACEHOLDER]", "")
	return replacetext(text, HREF_TOKEN_PLACEHOLDER, "")

// Shared admin_rank registry entries.

/// The marked_datum this refers to (a relation view: null once that is deleted).
/datum/admins/proc/marked_datum() as /datum
	return marked_datum

/// The owner this refers to (a relation view: null once that is deleted).
/datum/admins/proc/owner() as /client
	return owner

/// The channel the admin newscaster is working on: a picked network channel (a relation view) or the scratch one.
/datum/admins/proc/admincaster_feed_channel() as /datum/feed_channel
	return admincaster_feed_channel || admincaster_scratch_channel

/// Replaces our ranks (a relation list) with `new_ranks`.
/datum/admins/proc/set_ranks(list/datum/admin_rank/new_ranks) as null
	rel_clear(src, nameof(ranks))
	for(var/datum/admin_rank/rank as anything in new_ranks)
		rel_add(src, nameof(ranks), rank)

/// The client's admin datum (null for a non-admin). The one read accessor outside modules/admin/holder*; rights
/// questions go through admin_can().
/client/proc/admin_datum() as /datum/admins
	return holder
