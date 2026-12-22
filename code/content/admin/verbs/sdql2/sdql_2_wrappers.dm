// Wrappers for BYOND default procs which can't directly be called by call().

/proc/_abs(A as num) as num
	return abs(A)

/proc/_animate(atom/A, set_vars /*: list(text = json|/icon|/file|/matrix) */, time = 10 as num, loop = 1 as num, easing = LINEAR_EASING as num, flags = NONE as num) as null
	var/mutable_appearance/MA = new()
	for(var/v in set_vars)
		MA.set_var_by_name(v, set_vars[v])
	animate(A, appearance = MA, time, loop, easing, flags)

/proc/_acrccos(A as num) as num
	return arccos(A)

/proc/_arcsin(A as num) as num
	return arcsin(A)

/proc/_ascii2text(A as num) as text
	return ascii2text(A)

/proc/_block(Start /*: /turf */, End /*: /turf */) as /list /*returns: list(/turf)*/
	return block(Start, End)

/proc/_ckey(Key as text) as text
	return ckey(Key)

/proc/_ckeyEx(Key as text) as text
	return ckeyEx(Key)

/proc/_copytext(T as text, Start = 1 as num, End = 0 as num) as text
	return copytext(T, Start, End)

/proc/_cos(X as num) as num
	return cos(X)

/proc/_get_dir(Loc1 /*: /atom */, Loc2 /*: /atom */) as num
	return get_dir(Loc1, Loc2)

/proc/_get_dist(Loc1 /*: /atom */, Loc2 /*: /atom */) as num
	return get_dist(Loc1, Loc2)

/proc/_get_step(Ref /*: /atom */, Dir as num) as /turf
	return get_step(Ref, Dir)

/proc/_hearers(Depth = world.view as num|text, atom/Center) as /list /*returns: list(/mob)*/
	return hearers(Depth, Center)

/proc/_image(icon /*: /file|/icon */, loc /*: /atom */, icon_state as text, layer as num, dir as num) as /image
	return image(icon, loc, icon_state, layer, dir)

/proc/_istype(object /*: /datum|/client */, type /*: path */) as num
	return istype(object, type)

/proc/_ispath(path /*: path */, type /*: path */) as num
	return ispath(path, type)

/proc/_length(E /*: text|list(json|path|/datum)|/datum */) as num
	return length(E)

/proc/_link(thing /*: /client|/mob|/world */, url as text) as null
	thing << link(url)

/proc/_locate(X /*: num|text|path */, Y as num, Z as num) as /datum
	if (isnull(Y)) // Assuming that it's only a single-argument call.
		return locate(X)

	return locate(X, Y, Z)

/proc/_log(X as num, Y as num) as num
	return log(X, Y)

/proc/_lowertext(T as text) as text
	return lowertext(T)

/proc/_matrix(a as num, b as num, c as num, d as num, e as num, f as num) as /matrix
	return matrix(a, b, c, d, e, f)

/proc/_max(... /*: num|text|list(num|text) */) as num|text
	return max(arglist(args))

/proc/_md5(T /*: text|/file */) as text
	return md5(T)

/proc/_min(... /*: num|text|list(num|text) */) as num|text
	return min(arglist(args))

/proc/_new(type /*: path /datum */, arguments /*: list(json|path|/datum|/client|/file) */) as /datum /*returns: instance(type)*/
	return new type (arglist(arguments))

/proc/_num2text(N as num, SigFig = 6 as num) as text
	return num2text(N, SigFig)

/proc/_ohearers(Dist as num|text, atom/Center) as /list /*returns: list(/mob)*/
	return ohearers(Dist, Center)

/proc/_orange(Dist as num|text, atom/Center) as /list /*returns: list(/atom)*/
	return orange(Dist, Center)

/proc/_output(thing /*: /client|/mob|/world */, msg as text, control as text) as null
	thing << output(msg, control)

/proc/_oview(Dist as num|text, atom/Center) as /list /*returns: list(/atom)*/
	return oview(Dist, Center)

/proc/_oviewers(Dist as num|text, atom/Center) as /list /*returns: list(/mob)*/
	return oviewers(Dist, Center)

/proc/_params2list(Params as text) as /list /*returns: list(text = text)*/
	return params2list(Params)

/proc/_pick(...) /*returns: json|path|/datum|/world|/client|/file|/icon|/proc|/image|/mutable_appearance*/
	return pick(arglist(args))

/proc/_prob(P as num) as num
	return prob(P)

/proc/_rand(L = 0 as num, H = 1 as num) as num
	return rand(L, H)

/proc/_range(Dist as num|text, atom/Center) as /list /*returns: list(/atom)*/
	return range(Dist, Center)

/proc/_regex(pattern as text, flags as text) as /regex
	return regex(pattern, flags)

/proc/_REGEX_QUOTE(text as text) as text
	return REGEX_QUOTE(text)

/proc/_REGEX_QUOTE_REPLACEMENT(text as text) as text
	return REGEX_QUOTE_REPLACEMENT(text)

/proc/_replacetext(Haystack as text, Needle /*: text|/regex */, Replacement /*: text|/proc */, Start = 1 as num,End = 0 as num) as text
	return replacetext(Haystack, Needle, Replacement, Start, End)

/proc/_replacetextEx(Haystack as text, Needle /*: text|/regex */, Replacement /*: text|/proc */, Start = 1 as num,End = 0 as num) as text
	return replacetextEx(Haystack, Needle, Replacement, Start, End)

/proc/_rgb(R as num, G as num, B as num) as text
	return rgb(R, G, B)

/proc/_rgba(R as num, G as num, B as num, A as num) as text
	return rgb(R, G, B, A)

/proc/_roll(dice as num|text) as num
	return roll(dice)

/proc/_round(A as num, B = 1 as num) as num
	return round(A, B)

/proc/_sin(X as num) as num
	return sin(X)

/proc/_list_add(list/L /*: list(T) */, ... /*: T */) as null
	if (args.len < 2)
		return
	L += args.Copy(2)

/proc/_list_copy(list/L /*: list(T) */, Start = 1 as num, End = 0 as num) as /list /*returns: list(T)*/
	return L.Copy(Start, End)

/proc/_list_cut(list/L /*: list(T) */, Start = 1 as num, End = 0 as num) as null
	L.Cut(Start, End)

/proc/_list_find(list/L /*: list(T) */, Elem /*: T */, Start = 1 as num, End = 0 as num) as num
	return L.Find(Elem, Start, End)

/proc/_list_insert(list/L /*: list(T) */, Index as num, Item /*: T */) as num
	return L.Insert(Index, Item)

/proc/_list_join(list/L /*: list(T) */, Glue as text, Start = 0 as num, End = 1 as num) as text
	return L.Join(Glue, Start, End)

/proc/_list_remove(list/L /*: list(T) */, ... /*: T */) as null
	if (args.len < 2)
		return
	L -= args.Copy(2)

/proc/_list_set(list/L /*: list(T) */, key /*: text|num|path|/datum */, value /*: json|path|/datum|/icon|/proc|/file|/client */) as null
	L[key] = value

/proc/_list_numerical_add(L /*: list(T) */, key /*: text|num|path|/datum */, num as num) as null
	L[key] += num

/proc/_list_swap(list/L /*: list(T) */, Index1 as num, Index2 as num) as null
	L.Swap(Index1, Index2)

/proc/_walk(ref /*: /atom/movable */, dir as num, lag as num) as null
	walk(ref, dir, lag)

/proc/_walk_towards(ref /*: /atom/movable */, trg /*: /atom */, lag as num) as null
	walk_towards(ref, trg, lag)

/proc/_walk_to(ref /*: /atom/movable */, trg /*: /atom */, min as num, lag as num) as null
	walk_to(ref, trg, min, lag)

/proc/_walk_away(ref /*: /atom/movable */, trg /*: /atom */, max as num, lag as num) as null
	walk_away(ref, trg, max, lag)

/proc/_walk_rand(ref /*: /atom/movable */, lag as num) as null
	walk_rand(ref, lag)

/proc/_step(ref /*: /atom/movable */, dir as num) as null
	step(ref, dir)

/proc/_step_rand(ref /*: /atom/movable */) as null
	step_rand(ref)

/proc/_step_to(ref /*: /atom/movable */, trg /*: /atom */, min as num) as null
	step_to(ref, trg, min)

/proc/_step_towards(ref /*: /atom/movable */, trg /*: /atom */) as null
	step_towards(ref, trg)

/proc/_step_away(ref /*: /atom/movable */, trg /*: /atom */, max as num) as null
	step_away(ref, trg, max)
