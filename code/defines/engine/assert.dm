#undef ASSERT

/// Override BYOND's native ASSERT to optionally specify a message
#define ASSERT(condition, message...) \
	if (!(condition)) { \
		CRASH(assertion_message(__FILE__, __LINE__, #condition, ##message)) \
	}

/proc/assertion_message(file as text, line as num, condition as text, message as text) as text
	if (!isnull(message))
		message = " - [message]"

	return "[file]:[line]:Assertion failed: [condition][message]"
