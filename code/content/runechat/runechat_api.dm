// The runechat system's API (code/datums/runechat_service.dm declares the system).
//
//   SSrunechat.enqueue(message, list(args))   queue a message's finish (message.finish_image_generation(args...)); the kernel delivers it, oldest
//                                             first. Returns the queued row.
//   SSrunechat.dequeue(row)                                   drop a queued call whose message went away first

/datum/system/runechat/proc/enqueue(datum/chatmessage/message, list/with) as /list /*returns: tuple(/datum/chatmessage, list(json)|null)*/
	var/list/row = list(message, with)
	message_queue += list(row)
	wake_work_item(PROC_REF(deliver_messages))
	return row

/datum/system/runechat/proc/dequeue(list/row) as null
	var/at = message_queue.Find(row)
	if(!at)
		return
	message_queue.Cut(at, at + 1)
	if(at < deliver_cursor)
		deliver_cursor-- // a message before the cursor left: the next one slid down
