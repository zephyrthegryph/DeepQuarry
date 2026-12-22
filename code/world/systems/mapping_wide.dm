// Exact wide integers (continuous_space.md step 5, "far origins"): the page coordinates of the exterior route (mapping_exterior.dm) past 2^24.
//
// DM numbers are 32-bit floats, exact whole numbers only up to 2^24, and "[n]" prints a number of seven digits or more in exponent form. A page
// coordinate is therefore a wide integer: a plain number while its magnitude is at most WIDE_SMALL_MAX (999999: it prints exactly and every
// sum of two stays exact), else list(high, mid, low) with value high * 10^12 + mid * 10^6 + low, mid and low in 0..999999 and high signed,
// |high| < WIDE_HIGH_MAX (the range is past +-2^61). Every value has exactly one normal form (wide_norm()), so equal values print the same
// text (wide_text(): the decimal digits, which never collide) and compare equal. Sums and differences are exact in limbs (each limb sum stays
// below 2^24); a value is turned back into a plain number only where it fits exactly (wide_to_num()), and a cell distance past 2^24 saturates
// with a flag (wide_cells()). The text is built number first (no "<constant prefix>[number]" shape: doc/rewrite/byond_string_stall.md).

/// TRUE when `v` is a whole number DM holds exactly (|v| <= 2^24).
/proc/wide_valid_num(v) as num
	return isnum(v) && v == round(v) && abs(v) <= EXTERIOR_EXACT_LIMIT

/// The normal form of three limbs (any signs, each below 2^24 in magnitude): a plain number when the value is within WIDE_SMALL_MAX, else
/// list(high, mid, low); null when the value is past the range (|high| would reach WIDE_HIGH_MAX).
/proc/wide_carry(high as num, mid as num, low as num) /*returns: num|list(num)|null*/
	var/carry = round(low / WIDE_LIMB)
	low -= carry * WIDE_LIMB
	while(low < 0)
		low += WIDE_LIMB
		carry--
	while(low >= WIDE_LIMB)
		low -= WIDE_LIMB
		carry++
	mid += carry
	carry = round(mid / WIDE_LIMB)
	mid -= carry * WIDE_LIMB
	while(mid < 0)
		mid += WIDE_LIMB
		carry--
	while(mid >= WIDE_LIMB)
		mid -= WIDE_LIMB
		carry++
	high += carry
	if(abs(high) >= WIDE_HIGH_MAX)
		return null
	if(!high && !mid)
		return low // 0..999999
	if(high == -1 && mid == WIDE_LIMB - 1 && low > 0)
		return low - WIDE_LIMB // -999999..-1
	return list(high, mid, low)

/// The normal form of `v` (a number or three limbs), or null when it is no whole number in range.
/proc/wide_norm(v /*: num|list(num)|null */) /*returns: num|list(num)|null*/
	if(isnum(v))
		if(!wide_valid_num(v))
			return null
		if(abs(v) <= WIDE_SMALL_MAX)
			return v
		return wide_carry(0, 0, v)
	if(!islist(v))
		return null
	var/list/L = v
	if(length(L) != 3)
		return null
	for(var/limb in L)
		if(!wide_valid_num(limb))
			return null
	return wide_carry(L[1], L[2], L[3])

/// The three limbs of `v` (a number in range or a normal list): list(high, mid, low), mid and low in 0..999999.
/proc/wide_limbs(v /*: num|list(num) */) as /list /*returns: list(num)*/
	if(islist(v))
		return v
	var/carry = round(v / WIDE_LIMB)
	var/low = v - carry * WIDE_LIMB
	while(low < 0)
		low += WIDE_LIMB
		carry--
	while(low >= WIDE_LIMB)
		low -= WIDE_LIMB
		carry++
	if(carry < 0)
		return list(-1, carry + WIDE_LIMB, low)
	return list(0, carry, low)

/// a + b, exact (null past the range).
/proc/wide_add(a /*: num|list(num) */, b /*: num|list(num) */) /*returns: num|list(num)|null*/
	if(isnum(a) && isnum(b) && abs(a) <= WIDE_SMALL_MAX && abs(b) <= WIDE_SMALL_MAX)
		var/sum = a + b
		if(abs(sum) <= WIDE_SMALL_MAX)
			return sum
	var/list/A /*: list(num) */ = wide_limbs(a)
	var/list/B /*: list(num) */ = wide_limbs(b)
	return wide_carry(A[1] + B[1], A[2] + B[2], A[3] + B[3])

/// -a, exact.
/proc/wide_neg(a /*: num|list(num) */) /*returns: num|list(num)|null*/
	if(isnum(a))
		return wide_norm(-a)
	var/list/A /*: list(num) */ = a
	return wide_carry(-A[1], -A[2], -A[3])

/// a - b, exact (null past the range).
/proc/wide_sub(a /*: num|list(num) */, b /*: num|list(num) */) /*returns: num|list(num)|null*/
	if(isnum(a) && isnum(b) && abs(a) <= WIDE_SMALL_MAX && abs(b) <= WIDE_SMALL_MAX)
		var/difference = a - b
		if(abs(difference) <= WIDE_SMALL_MAX)
			return difference
	var/list/B /*: list(num) */ = wide_limbs(b)
	var/list/A /*: list(num) */ = wide_limbs(a)
	return wide_carry(A[1] - B[1], A[2] - B[2], A[3] - B[3])

/// The sign of a normal wide integer: -1, 0 or 1.
/proc/wide_sign(a /*: num|list(num) */) as num
	if(isnum(a))
		return a > 0 ? 1 : (a < 0 ? -1 : 0)
	var/list/A /*: list(num) */ = a
	return A[1] < 0 ? -1 : 1 // a list is never zero, and with a high limb of 0 it is past WIDE_SMALL_MAX

/// -1, 0 or 1 as a is below, equal to or above b.
/proc/wide_cmp(a /*: num|list(num) */, b /*: num|list(num) */) as num
	if(isnum(a) && isnum(b))
		return a > b ? 1 : (a < b ? -1 : 0)
	var/difference = wide_sub(a, b)
	return isnull(difference) ? (wide_sign(a) >= wide_sign(b) ? 1 : -1) : wide_sign(difference)

/// The six digits of `n` (0..999999), zero padded: the number first, then its leading "1" cut (no constant-prefix text is built).
/proc/wide_digits6(n as num) as text
	return copytext(num2text(WIDE_LIMB + n, 8), 2)

/// The decimal text of `a` (normal form or any number in range): exact, so two values print alike only when they are equal.
/proc/wide_text(a /*: num|list(num) */) as text
	if(isnum(a) && abs(a) <= WIDE_SMALL_MAX)
		return "[a]"
	var/list/A /*: list(num) */ = isnum(a) ? wide_norm(a) : a
	if(isnum(A))
		return "[A]"
	if(A[1] < 0)
		return "-[wide_text(wide_neg(A))]"
	if(!A[1])
		return "[A[2]][wide_digits6(A[3])]"
	return "[num2text(A[1], 8)][wide_digits6(A[2])][wide_digits6(A[3])]"

/// The wide integer a decimal text names ("-1152921504606846976"), or null when it is not one in range.
/proc/wide_parse(text as text) /*returns: num|list(num)|null*/
	if(!istext(text) || !length(text))
		return null
	var/sign = 1
	if(copytext(text, 1, 2) == "-")
		sign = -1
		text = copytext(text, 2)
	var/digits = length(text)
	if(!digits || digits > 19)
		return null
	for(var/i in 1 to digits)
		var/c = text2ascii(text, i)
		if(c < 48 || c > 57)
			return null
	var/low = text2num(copytext(text, max(1, digits - 5)))
	var/mid = digits > 6 ? text2num(copytext(text, max(1, digits - 11), digits - 5)) : 0
	var/high = digits > 12 ? text2num(copytext(text, 1, digits - 11)) : 0
	return wide_carry(sign * high, sign * mid, sign * low)

/// `a` with its value rounded down to a multiple of `step` (a divisor of WIDE_LIMB): the base page of a far frame.
/proc/wide_floor(a /*: num|list(num) */, step as num) /*returns: num|list(num)|null*/
	var/list/A /*: list(num) */ = wide_limbs(isnum(a) ? wide_norm(a) : a)
	var/low = A[3] - (A[3] % step)
	return wide_carry(A[1], A[2], low)

/// `a` as a plain number when its value is exact in DM (|a| <= 2^24), else null.
/proc/wide_to_num(a /*: num|list(num) */) as num|null
	if(isnum(a))
		return wide_valid_num(a) ? a : null
	var/list/A /*: list(num) */ = a
	if(A[1] < 0)
		var/negated = wide_to_num(wide_neg(A))
		return isnull(negated) ? null : -negated
	if(A[1] || A[2] > 16 || (A[2] == 16 && A[3] > 777216))
		return null
	return A[2] * WIDE_LIMB + A[3]

/// A cell distance: `pages` whole pages of `size` cells plus `extra` cells, list(cells, saturated). Exact whenever the true distance is at most
/// 2^24; past it the distance is +-2^24 and `saturated` is TRUE.
/proc/wide_cells(pages /*: num|list(num)|null */, size as num, extra as num) as /list /*returns: list(num)*/
	var/n = isnull(pages) ? null : wide_to_num(pages)
	if(isnull(n) || abs(n) > EXTERIOR_EXACT_LIMIT / size)
		var/sign = isnull(pages) ? 1 : wide_sign(pages)
		return list(sign * EXTERIOR_EXACT_LIMIT, TRUE)
	var/cells = n * size + extra
	if(abs(cells) > EXTERIOR_EXACT_LIMIT)
		return list((cells < 0 ? -1 : 1) * EXTERIOR_EXACT_LIMIT, TRUE)
	return list(cells, FALSE)

/// 2^k as a wide integer (k up to 61).
/proc/wide_pow2(k as num) /*returns: num|list(num)|null*/
	. = 1
	for(var/i in 1 to k)
		. = wide_add(., .)
