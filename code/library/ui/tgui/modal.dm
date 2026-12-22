/**
 * tgui modals
 *
 * Allows creation of modals within tgui.
 */

// A host's current modal is SStgui's (owned there: a deleted modal leaves on its own); tgui_modal_current() and friends are in
// code/controllers/subsystems/tgui.dm.

/**
 * The two modal actions every window has (engine window actions, answered in tgui_act() beside the layout toggle; a modal opens through the
 * host's op bound to "modal:<id>", an asks() question shown inline): `modal_answer` answers the current modal and `modal_close` clears it.
 * `id` is the modal's text id, `answer` the modal's answer text after the current modal's preprocess_answer().
 */
/proc/tgui_modal_window_answer(datum/host, mob/user, id as text, answer as text) as num
	id = ui_text(id, 64)
	if(isnull(id))
		log_world("UI: [user] answered a modal of [host.type]'s window with no id: refused")
		return FALSE
	// An answer names the modal it answers: one that was replaced since the client drew it (a late click) must not land on the new question.
	var/datum/tgui_modal/current = tgui_modal_current(host)
	if(!current)
		return FALSE
	if("[current.id]" != id)
		log_world("UI: [user] answered modal '[id]' of [host.type]'s window, but its modal is '[current.id]': refused")
		return FALSE
	if(!current.permits(user))
		log_world("UI: [user] answered modal '[id]' of [host.type]'s window, a question put to someone else: refused")
		return FALSE
	answer = tgui_modal_preprocess_answer(host, ui_text(answer, TGUI_MODAL_INPUT_MAX_LENGTH))
	// A current modal that handled the answer itself (a prompt's modal) needs nothing more.
	var/delegated = tgui_modal_answer(host, id, answer)
	// A question of an op (asks(..., inline)) that refused the answer stays open for another try: answered, it is gone already.
	if(istype(tgui_modal_current(host), /datum/tgui_modal/prompt))
		return TRUE
	tgui_modal_clear(host)
	return delegated ? TRUE : FALSE

/// The client closed the window's modal `id` (any modal when it names none: the older windows send no id). Only a user the modal's question is put to may close it.
/proc/tgui_modal_window_close(datum/host, mob/user, id as text) as num
	var/datum/tgui_modal/current = tgui_modal_current(host)
	if(!current)
		return TRUE
	id = ui_text(id, 64)
	if(!isnull(id) && "[current.id]" != id)
		log_world("UI: [user] closed modal '[id]' of [host.type]'s window, but its modal is '[current.id]': refused")
		return FALSE
	if(!current.permits(user))
		log_world("UI: [user] closed a modal of [host.type]'s window put to someone else: refused")
		return FALSE
	tgui_modal_clear(host)
	return TRUE

/**
 * Call this from tgui_data() to return modal information if needed

 * Arguments:
 * * source - The source datum
 */
/proc/tgui_modal_data(datum/source) as /list /*returns: list(text = json)*/
	ASSERT(istype(source))

	var/datum/tgui_modal/current = tgui_modal_current(source)
	if(!current)
		return null

	return current.to_data()

/**
 * Clears the current modal for a given datum
 *
 * Arguments:
 * * source - The source datum
 */
/proc/tgui_modal_clear(datum/source) as num
	ASSERT(istype(source))

	var/datum/tgui_modal/previous = tgui_modal_current(source)
	if(!previous)
		return FALSE

	tgui_modal_detach(source) // detached, not disposed: closed() still runs on it

	SStgui.update_uis(source)
	previous.closed()
	return TRUE

/**
 * Opens a message TGUI modal
 *
 * Arguments:
 * * source - The source datum
 * * id - The ID of the modal
 * * text - The text to display above the answers
 * * arguments - List of arguments passed to and from JS (mostly useful for chaining modals)
 */
/proc/tgui_modal_message(datum/source, id as text, text = "Default modal message" as text, arguments /*: list(text = json|path|/datum)|null */) as num
	ASSERT(length(id))

	var/datum/tgui_modal/modal = new(id, text, arguments)
	return tgui_modal_new(source, modal)

/**
 * Opens a text input TGUI modal
 *
 * Arguments:
 * * source - The source datum
 * * id - The ID of the modal
 * * text - The text to display above the answers
 * * arguments - List of arguments passed to and from JS (mostly useful for chaining modals)
 * * value - The default value of the input
 * * max_length - The maximum char length of the input
 */
/proc/tgui_modal_input(datum/source, id as text, text = "Default modal message" as text, arguments /*: list(text = json|path|/datum)|null */, value = "" as text, max_length = TGUI_MODAL_INPUT_MAX_LENGTH as num) as num
	ASSERT(length(id))
	ASSERT(max_length > 0)

	var/datum/tgui_modal/input/modal = new(id, text, arguments, value, max_length)
	return tgui_modal_new(source, modal)

/**
 * Opens a dropdown input TGUI modal
 *
 * Internally checks if the answer is in the list of choices.
 * Arguments:
 * * source - The source datum
 * * id - The ID of the modal
 * * text - The text to display above the answers
 * * arguments - List of arguments passed to and from JS (mostly useful for chaining modals)
 * * value - The default value of the dropdown
 * * choices - The list of available choices in the dropdown
 */
/proc/tgui_modal_choice(datum/source, id as text, text = "Default modal message" as text, arguments /*: list(text = json|path|/datum)|null */, value = "" as text, choices /*: list(text)|null */) as num
	ASSERT(length(id))

	var/datum/tgui_modal/input/choice/modal = new(id, text, arguments, value, choices)
	return tgui_modal_new(source, modal)

/**
 * Registers a given modal to a source. Private.
 *
 * Arguments:
 * * source - The source datum
 * * modal - The datum/tgui_modal to register
 * * replace_previous - Whether any modal currently assigned to source should be replaced
 * * instant_update - Whether the changes should reflect immediately
 */
/proc/tgui_modal_new(datum/source, datum/tgui_modal/modal = null, replace_previous = TRUE as num, instant_update = TRUE as num) as num
	ASSERT(istype(source))
	ASSERT(istype(modal))

	var/datum/tgui_modal/previous = tgui_modal_current(source)
	if(previous && !replace_previous)
		return FALSE

	rel_set(modal, nameof(modal.owning_source), source)

	// Previous one should get GC'd (a question it showed ends cancelled)
	if(previous && previous != modal)
		tgui_modal_detach(source) // the replaced modal is detached, not disposed: closed() still runs on it
	tgui_modal_attach(source, modal)
	if(previous && previous != modal)
		previous.closed()
	if(instant_update)
		SStgui.update_uis(source)
	return TRUE

/**
 * Calls the source's currently assigned modal's (if there is one) on_answer() proc. Private.
 *
 * Arguments:
 * * source - The source datum
 * * id - The ID of the modal
 * * answer - The provided answer
 */
/proc/tgui_modal_answer(datum/source, id as text, answer = "" as num|text) as num
	ASSERT(istype(source))

	var/datum/tgui_modal/current = tgui_modal_current(source)
	if(!current)
		return FALSE

	return current.on_answer(answer)

/**
 * Passes an answer from JS through the modal's proc.
 *
 * Used namely for cutting the text short if it's longer
 * than an input modal's max_length.
 * Arguments:
 * * source - The source datum
 * * answer - The provided answer
 */
/proc/tgui_modal_preprocess_answer(datum/source, answer = "" as text) as num|text
	ASSERT(istype(source))

	var/datum/tgui_modal/current = tgui_modal_current(source)
	if(!current)
		return answer

	return current.preprocess_answer(answer)

/**
 * Modal datum (contains base information for a modal)
 */
/datum/tgui_modal
	var/tmp/datum/owning_source
	var/id //: text|null
	var/text as text|null
	var/list/arguments //: list(text = /datum|json|path)
	var/modal_type = "message" as text

/datum/tgui_modal/New(id /*: text|null */, text as text, list/arguments /*: list(text = json|path|/datum) */)
	src.id = id
	src.text = text
	src.arguments = arguments

/**
 * Called when it's time to pre-process the answer before using it
 *
 * Arguments:
 * * answer - The answer, a nullable text
 */
/datum/tgui_modal/proc/preprocess_answer(answer as text) as num|text
	return reject_bad_text(answer, TGUI_MODAL_INPUT_MAX_LENGTH) // bleh

/// Whether `user` may answer or close this modal: a modal of the window is anyone's who works the window, unless its question names an answerer.
/datum/tgui_modal/proc/permits(mob/user) as num
	return TRUE

/**
 * Called when a modal receives an answer. TRUE when the modal handled it (a prompt's modal answers its prompt); a plain modal
 * leaves the answer to its window's own action (the modal_answer op), so it returns FALSE. (The old run-time-named `delegate`
 * procs were never set by any caller and are gone: runtime/docs/typed_contracts.md section 8.)
 *
 * Arguments:
 * * answer - The answer, a nullable text
 */
/datum/tgui_modal/proc/on_answer(answer as num|text) as num
	return FALSE

/**
 * Creates a list that describes a modal visually to be passed to JS
 */
/datum/tgui_modal/proc/to_data() as /list /*returns: list(text = json)*/
	. = list()
	.["id"] = id
	.["text"] = text
	.["args"] = arguments || list()
	.["type"] = modal_type

/**
 * Input modal - has a text entry that can be used to enter an answer
 */
/datum/tgui_modal/input
	modal_type = "input"
	var/value //: json|path|/datum|/client|/file|null
	var/max_length //: num|null

/datum/tgui_modal/input/New(id /*: text|null */, text as text, list/arguments /*: list(text = json|path|/datum) */, value /*: json|path|/datum|/client|/file|null */, max_length as num)
	..(id, text, arguments)
	src.value = value
	src.max_length = max_length

/datum/tgui_modal/input/preprocess_answer(answer as text)
	. = ..(answer)
	if(length(answer) > max_length)
		. = copytext(., 1, max_length + 1)

/datum/tgui_modal/input/to_data()
	. = ..()
	.["value"] = value

/**
 * Choice modal - has a dropdown menu that can be used to select an answer
 */
/datum/tgui_modal/input/choice
	modal_type = "choice"
	var/choices //: list(text)|null

/datum/tgui_modal/input/choice/New(id /*: text|null */, text as text, list/arguments /*: list(text = json|path|/datum) */, value as text, choices /*: list(text)|null */)
	..(id, text, arguments, value, TGUI_MODAL_INPUT_MAX_LENGTH) // Max length doesn't really matter in dropdowns, but whatever
	src.choices = choices

/datum/tgui_modal/input/choice/on_answer(answer as text)
	if(answer in choices) // Make sure the answer is actually in our choices!
		return ..(answer, arguments)
	return FALSE

/datum/tgui_modal/input/choice/to_data()
	. = ..()
	.["choices"] = choices

/**
 * Bento modal - Similar to choice, it displays the choices in a grid of images
 *
 * The returned answer is the index of the choice.
 */
/datum/tgui_modal/input/bento
	modal_type = "bento"
	var/choices //: list(text)|null

/datum/tgui_modal/input/bento/New(id /*: text|null */, text as text, list/arguments /*: list(text = json|path|/datum) */, value as text, choices /*: list(text)|null */)
	..(id, text, arguments, text2num(value), TGUI_MODAL_INPUT_MAX_LENGTH) // Max length doesn't really matter in here, but whatever
	src.choices = choices

/datum/tgui_modal/input/bento/preprocess_answer(answer as text)
	return text2num(answer) || 0

/datum/tgui_modal/input/bento/on_answer(answer as num)
	if(answer >= 1 && answer <= length(choices)) // Make sure the answer index is actually in our indexes!
		return ..(answer, arguments)
	return FALSE

/datum/tgui_modal/input/bento/to_data()
	. = ..()
	.["choices"] = choices

//Bento modal but takes spritesheet classes as choices
/datum/tgui_modal/input/bento/spritesheet
	modal_type = "bentospritesheet"

/**
 * Boolean modal - has yes/no buttons that do different actions depending on which is pressed
 */
/datum/tgui_modal/boolean
	modal_type = "boolean"
	var/yes_text //: text|null
	var/no_text //: text|null

/datum/tgui_modal/boolean/New(id /*: text|null */, text as text, list/arguments /*: list(text = json|path|/datum) */, yes_text as text, no_text as text)
	..(id, text, arguments)
	src.yes_text = yes_text
	src.no_text = no_text

/datum/tgui_modal/boolean/preprocess_answer(answer as text)
	return text2num(answer) || FALSE

/datum/tgui_modal/boolean/on_answer(answer as num)
	if(answer)
		return ..(answer, arguments)
	return FALSE

/datum/tgui_modal/boolean/to_data()
	. = ..()
	.["yes_text"] = yes_text
	.["no_text"] = no_text

/// The modal went away without an answer (cleared, closed by the client, replaced): a question it showed ends cancelled.
/datum/tgui_modal/proc/closed() as null
	return

/// The owning_source this refers to (a relation view: null once that is deleted).
/datum/tgui_modal/proc/owning_source() as /datum
	return owning_source

CAPABILITIES(/datum/tgui_modal)
	ref_one(nameof(owning_source))
