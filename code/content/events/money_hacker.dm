GLOBAL_VAR_INIT(account_hack_attempted, 0) //: num|null

/datum/event/money_hacker
	var/tmp/datum/money_account/affected_account
	endWhen = 100
	COOLDOWN_DECLARE(end_time)

CAPABILITIES(/datum/event/money_hacker)
	ref_one(nameof(affected_account), /datum/money_account)

/datum/event/money_hacker/setup()
	COOLDOWN_START(src, end_time, 10 MINUTES)
	if(REGISTRY_COUNT(REGISTRY_MONEY_ACCOUNTS))
		rel_set(src, nameof(affected_account), pick(REGISTRY_MEMBERS(REGISTRY_MONEY_ACCOUNTS)))

		GLOB.account_hack_attempted = 1
	else
		kill()

/datum/event/money_hacker/announce()
	var/message = "A brute force hack has been detected (in progress since [stationtime2text()]). The target of the attack is: Financial account #[affected_account().account_number], \
	without intervention this attack will succeed in approximately 10 minutes. Required intervention: temporary suspension of affected accounts until the attack has ceased. \
	Notifications will be sent as updates occur.<br>"
	var/my_department = "[station_name()] firewall subroutines"

	for(var/obj/machinery/message_server/MS in REGISTRY_MEMBERS(REGISTRY_MESSAGE_SERVERS))
		if(!MS.active) continue
		MS.send_rc_message(JOB_HEAD_OF_PERSONNEL + "'s Desk", my_department, message, "", "", 2)


/datum/event/money_hacker/tick()
	if(COOLDOWN_LAPSED(src, end_time))
		set_endWhen(activeFor)
	else
		set_endWhen(activeFor + 10)

/datum/event/money_hacker/end()
	var/message
	if(affected_account() && !affected_account().suspended)
		//hacker wins
		message = "The hack attempt has succeeded."

		//subtract the money
		var/lost = affected_account().money * 0.8 + (rand(2,4) - 2) / 10
		affected_account().debit(lost, "Unknown attacker", "Account intrusion loss", "Compromised GalaxyNet terminal")

		//create a taunting log entry
		var/datum/transaction/T = new()
		T.target_name = pick("","yo brotha from anotha motha","el Presidente","chieF smackDowN")
		T.purpose = pick("Ne$ ---ount fu%ds init*&lisat@*n","PAY BACK YOUR MUM","Funds withdrawal","pWnAgE","l33t hax","liberationez")
		T.amount = pick("","([rand(0,99999)])","alla money","9001$","HOLLA HOLLA GET DOLLA","([lost])")
		var/date1 = "31 December, 1999"
		var/date2 = "[num2text(rand(1,31))] [pick("January","February","March","April","May","June","July","August","September","October","November","December")], [rand(1000,3000)]"
		T.date = pick("", GLOB.current_date_string, date1, date2)
		var/time1 = rand(0, 99999999)
		var/time2 = "[round(time1 / 36000)+12]:[(time1 / 600 % 60) < 10 ? add_zero(time1 / 600 % 60, 1) : time1 / 600 % 60]"
		T.time = pick("", stationtime2text(), time2)
		T.source_terminal = pick("","[pick("Biesel","New Gibson")] GalaxyNet Terminal #[rand(111,999)]","your mums place","nantrasen high CommanD")

		var/datum/money_account/account = affected_account()
		rel_add(account, nameof(account.transaction_log), T)

	else
		//crew wins
		message = "The attack has ceased, the affected accounts can now be brought online."

	var/my_department = "[station_name()] firewall subroutines"

	for(var/obj/machinery/message_server/MS in REGISTRY_MEMBERS(REGISTRY_MESSAGE_SERVERS))
		if(!MS.active) continue
		MS.send_rc_message(JOB_HEAD_OF_PERSONNEL + "'s Desk", my_department, message, "", "", 2)

/// Accessor for the affected_account var.
/datum/event/money_hacker/proc/affected_account() as /datum/money_account
	return affected_account
