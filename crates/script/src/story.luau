--!nonstrict
-- Conversations and quest conditions: the Luau half of story.rs. A .yarn file compiles to a
-- module of nodes (story.rs's compile_yarn, one Luau line per Yarn line). A conversation
-- runs them in a coroutine that pauses whenever the player has to read or pick, and
-- `__story_tick` resumes it every frame. In the compiled code `S` is the conversation (its
-- lines, options and commands) and `F` is the facts.
-- `__story_*` and `__quest_*` are story.rs's Rust functions.

local module_of = __story_module
local version_of = __story_version
local visit = __story_visit
local once_seen = __story_once
local owner_now = __story_owner
local set_owner = __story_set_owner
local report = __story_report
local take = __story_take
local dt_now = __story_dt
local new_id = __story_new_id
local has_api = __story_has_api
local log_error = __story_error
local spots_begin = __story_spots_begin
local spots_poll = __story_spots_poll
local spots_end = __story_spots_end
local spots_say = __story_spots_say
local standing_at = __story_standing_at
local spots_roll = __story_spots_roll
local spots_left = __story_spots_left
local check_get = __story_check_get
local check_set = __story_check_set
local luck_op = __story_luck
local settings_now = __story_settings
local settings_set = __story_settings_set
local real_dt = __story_real_dt
local bark_say = __story_bark_say
local speak = __story_speak
local tr = __story_tr
local name_of = __story_name
local quest_module = __quest_module
local quest_ctl = __quest_ctl
local story_near = __story_near
local story_info = __story_info
local story_event = __story_event
local direct = __story_direct
local call_api = api
local say = print
local warn_log = warn
local F = facts
local cutscenes = cutscene
local yield = coroutine.yield
local resume = coroutine.resume
local status = coroutine.status
local frame_info = debug.info

-- What the runner yields when it waits for the player (task.wait yields "wait").
local PAUSE = table.freeze({})
-- What `<<stop>>` and `<<return>>` hand back up through the node's code.
local STOP = table.freeze({ stop = true })
local BACK = table.freeze({ back = true })

-- ------------------------------------------------------------------------- values

-- Yarn's operators. A fact that was never set counts as 0, "" or false next to a value of
-- that kind, so `$coins > 3` works before anything set $coins.
local Ops = {}

-- An error at the .yarn line that called (compiled lines carry their file's line).
local function fail(message: string)
	for level = 2, 30 do
		local src, line = frame_info(level, "sl")
		if src == nil then
			break
		end
		if string.sub(src, -5) == ".yarn" then
			local file = string.gsub(src, "^[@=]", "")
			error(`{file}:{line}: {message}`, 0)
		end
	end
	error(message, 0)
end

local function text_of(v: any): string
	if v == nil then
		return ""
	elseif type(v) == "number" then
		if v == math.floor(v) and math.abs(v) < 1e15 then
			return string.format("%d", v)
		end
		local s = string.format("%.4f", v)
		s = (string.gsub(s, "0+$", ""))
		return (string.gsub(s, "%.$", ""))
	end
	return tostring(v)
end
Ops.text = text_of

local function num(v: any): number
	if v == nil then
		return 0
	elseif type(v) == "number" then
		return v
	elseif type(v) == "boolean" then
		return if v then 1 else 0
	end
	local n = tonumber(v)
	if n == nil then
		fail(`"{text_of(v)}" isn't a number`)
	end
	return n :: number
end

local function blank_like(v: any): any
	local t = type(v)
	if t == "number" then
		return 0
	elseif t == "string" then
		return ""
	elseif t == "boolean" then
		return false
	end
	return nil
end

function Ops.eq(a: any, b: any): boolean
	if a == nil then
		a = blank_like(b)
	end
	if b == nil then
		b = blank_like(a)
	end
	return a == b
end

function Ops.lt(a: any, b: any): boolean
	if type(a) == "string" and type(b) == "string" then
		return a < b
	end
	return num(a) < num(b)
end

function Ops.le(a: any, b: any): boolean
	if type(a) == "string" and type(b) == "string" then
		return a <= b
	end
	return num(a) <= num(b)
end

-- `+` adds numbers and joins text.
function Ops.add(a: any, b: any): any
	if type(a) == "string" or type(b) == "string" then
		return text_of(a) .. text_of(b)
	end
	return num(a) + num(b)
end

function Ops.sub(a: any, b: any): number
	return num(a) - num(b)
end

function Ops.mul(a: any, b: any): number
	return num(a) * num(b)
end

function Ops.div(a: any, b: any): number
	local d = num(b)
	if d == 0 then
		fail("divided by zero")
	end
	return num(a) / d
end

function Ops.mod(a: any, b: any): number
	local d = num(b)
	if d == 0 then
		fail("% by zero")
	end
	return num(a) % d
end

function Ops.neg(a: any): number
	return -num(a)
end

function Ops.xor(a: any, b: any): boolean
	return (not a) ~= (not b)
end

-- While a quest's conditions are evaluated: its id (for `role(...)`), and the story event
-- being handled (for `event(...)`).
local CURRENT_QUEST: string? = nil
local CURRENT_EVENT: any = nil

-- "@keeper" -> what filled the current quest's role keeper (names pass through).
local function resolve_name(name: string): string
	if string.sub(name, 1, 1) == "@" and CURRENT_QUEST ~= nil then
		local r = quest_ctl("role", CURRENT_QUEST, string.sub(name, 2))
		return if r == "" then name else r
	end
	return name
end

-- Yarn's functions, plus the quests' states. More in `dialogue.functions`.
local Funcs: { [string]: (...any) -> any } = {
	visited = function(title: string): boolean
		return visit(title, false) > 0
	end,
	visited_count = function(title: string): number
		return visit(title, false)
	end,
	random = function(): number
		return math.random()
	end,
	random_range = function(a: number, b: number): number
		return math.random(math.floor(num(a)), math.floor(num(b)))
	end,
	dice = function(sides: number): number
		return math.random(1, math.max(1, math.floor(num(sides))))
	end,
	round = function(x: number): number
		return math.floor(num(x) + 0.5)
	end,
	round_places = function(x: number, places: number): number
		local m = 10 ^ num(places)
		return math.floor(num(x) * m + 0.5) / m
	end,
	floor = function(x: number): number
		return math.floor(num(x))
	end,
	ceil = function(x: number): number
		return math.ceil(num(x))
	end,
	inc = function(x: number): number
		return math.floor(num(x)) + 1
	end,
	dec = function(x: number): number
		return math.ceil(num(x)) - 1
	end,
	decimal = function(x: number): number
		local n = num(x)
		return n - (if n < 0 then math.ceil(n) else math.floor(n))
	end,
	int = function(x: number): number
		local n = num(x)
		return if n < 0 then math.ceil(n) else math.floor(n)
	end,
	string = text_of,
	number = function(x: any): number
		return tonumber(x) or 0
	end,
	bool = function(x: any): boolean
		return x ~= nil and x ~= false and x ~= 0 and x ~= ""
	end,
	quest_state = function(id: string): string
		return quest_ctl("state", id)
	end,
	quest_active = function(id: string): boolean
		return quest_ctl("state", id) == "active"
	end,
	quest_done = function(id: string): boolean
		return quest_ctl("state", id) == "completed"
	end,
	-- The stage a quest is in ("" when none), and whether it ever reached one.
	quest_stage = function(id: string): string
		return quest_ctl("stage", id)
	end,
	quest_reached = function(id: string, stage: string): boolean
		return quest_ctl("reached", id, text_of(stage)) == "true"
	end,
	-- Whether the player stands within `meters` (3) of the entity of that name ("@role": what
	-- filled the quest's role; a place role: within the place).
	near = function(name: string, meters: number?): boolean
		return story_near(resolve_name(text_of(name)), tonumber(meters) or 3)
	end,
	-- What filled a role of the quest whose condition this is (its entity's name, its place's
	-- id, its value); quest_role names the quest (in dialogue).
	role = function(r: string): string
		if CURRENT_QUEST == nil then
			fail(`role("{text_of(r)}") is for a quest's own conditions; in dialogue write quest_role("quest", "{text_of(r)}")`)
		end
		return quest_ctl("role", CURRENT_QUEST :: string, text_of(r))
	end,
	quest_role = function(q: string, r: string): string
		return quest_ctl("role", text_of(q), text_of(r))
	end,
	-- How a role reads in text (a place's name rather than its id).
	quest_role_text = function(q: string, r: string): string
		return quest_ctl("role_text", text_of(q), text_of(r))
	end,
	-- The law (bounty.rs), of the region the watchman stopped the player in (else the one
	-- they stand in): bounty() chits owed, law_region() its name, crime() the crime they were
	-- stopped for (trespass, theft, assault, fled), stolen() how many stolen things they
	-- carry and stolen_goods() what, jail_days() the days the lockup would be (jail_time() in
	-- words), can_pay()
	-- whether they have the chits, can_let_off() whether the bounty is small enough to be
	-- talked out of (and they haven't been here yet), lockup() the lockup's name ("" with none),
	-- in_sanctuary() whether the watchman found them in a shrine (Round 44), forfeit() the
	-- chits confessing would cost them, abjure_days() how long they'd be barred, barred_days()
	-- what is left of a bar on the region (0: none).
	bounty = function(): number
		return tonumber(story_info("law", nil, "bounty")) or 0
	end,
	law_region = function(): string
		return text_of(story_info("law", nil, "region"))
	end,
	crime = function(): string
		return text_of(story_info("law", nil, "crime"))
	end,
	stolen = function(): number
		return tonumber(story_info("law", nil, "stolen")) or 0
	end,
	stolen_goods = function(): string
		return text_of(story_info("law", nil, "goods"))
	end,
	jail_days = function(): number
		return tonumber(story_info("law", nil, "days")) or 1
	end,
	-- The lockup's time in words: "a day", "3 days".
	jail_time = function(): string
		return text_of(story_info("law", nil, "time"))
	end,
	can_pay = function(): boolean
		return story_info("law", nil, "can_pay") == true
	end,
	can_let_off = function(): boolean
		return story_info("law", nil, "can_let_off") == true
	end,
	lockup = function(): string
		return text_of(story_info("law", nil, "lockup"))
	end,
	in_sanctuary = function(): boolean
		return story_info("law", nil, "sanctuary") == true
	end,
	forfeit = function(): number
		return tonumber(story_info("law", nil, "forfeit")) or 0
	end,
	abjure_days = function(): number
		return tonumber(story_info("law", nil, "abjure_days")) or 0
	end,
	barred_days = function(): number
		return tonumber(story_info("law", nil, "barred")) or 0
	end,
	-- The night watch (Round 45): in_the_dark() whether no light is on them but the watchman's
	-- lantern, walked_off() how often they walked off from the watch in the region, lodging()
	-- where they lodge there ("" nowhere: the `lodging` fact, a place id), watch_bribe() the
	-- chits a watchman takes to see nobody and can_bribe_watch() whether they have them,
	-- found_goods() what the morning's search turned up.
	in_the_dark = function(): boolean
		return story_info("law", nil, "dark") == true
	end,
	walked_off = function(): number
		return tonumber(story_info("law", nil, "walked_off")) or 0
	end,
	lodging = function(): string
		return text_of(story_info("law", nil, "lodging"))
	end,
	watch_bribe = function(): number
		return tonumber(story_info("law", nil, "bribe")) or 0
	end,
	can_bribe_watch = function(): boolean
		return story_info("law", nil, "can_bribe") == true
	end,
	found_goods = function(): string
		return text_of(story_info("law", nil, "found"))
	end,
	-- has_stolen(): whether they carry anything stolen (Round 46; the fence's other questions
	-- are of the speaker: fence_known() and the rest).
	has_stolen = function(): boolean
		return story_info("law", nil, "has_stolen") == true
	end,
	-- Robbed on the road (Round 49, bounty/robbed.rs): robbed_by() who robbed them last and
	-- it isn't settled ("" none) and robbed_goods() what of, as they say it ("my purse (40
	-- chits) and the pitchfork"); robbery_settled() and robbery_reported() of the latest one;
	-- can_report() whether there's one the watch hasn't been told of; goods_held() what the
	-- watch holds for them off a robber it took ("" nothing); region_owes() what a region
	-- answers for a robbery whose robber it didn't take in time (0 none).
	robbed_by = function(): string
		return text_of(story_info("law", nil, "robbed_by"))
	end,
	robbed_goods = function(): string
		return text_of(story_info("law", nil, "robbed_goods"))
	end,
	robbery_settled = function(): boolean
		return story_info("law", nil, "robbery_settled") == true
	end,
	robbery_reported = function(): boolean
		return story_info("law", nil, "robbery_reported") == true
	end,
	can_report = function(): boolean
		return story_info("law", nil, "can_report") == true
	end,
	goods_held = function(): string
		return text_of(story_info("law", nil, "goods_held"))
	end,
	region_owes = function(): number
		return tonumber(story_info("law", nil, "region_owes")) or 0
	end,
	-- watch_fetching() whether a watchman is gone for a robber now; answer_days() the days a
	-- region has to take a robber before it answers for the robbery.
	watch_fetching = function(): boolean
		return story_info("law", nil, "fetching") == true
	end,
	answer_days = function(): number
		return tonumber(story_info("law", nil, "answer_days")) or 0
	end,
	-- Bouts (bout.rs, Round 50): bout_on() whether one is being fought (or waited for) now;
	-- of bout `id` (the last one when left out), bout_how() how it ended (yielded, first_blood,
	-- fled, beaten, cut, gave_up, left, foul_blade, foul_spell, foul_yielded, foul_early,
	-- killed, stopped; "" before), bout_won() / bout_lost() and bout_tries(); bout_opponent()
	-- and bout_rules() of the last; bout_can_again() whether it can be fought again (lost or
	-- broken off, the opponent fit); bout_fouls() the player's fouls, all told.
	bout_on = function(): boolean
		return story_info("bout", "", "on") == true
	end,
	bout_how = function(id: string?): string
		return text_of(story_info("bout", if id == nil then "" else text_of(id), "how"))
	end,
	bout_won = function(id: string?): boolean
		return story_info("bout", if id == nil then "" else text_of(id), "won") == true
	end,
	bout_lost = function(id: string?): boolean
		return story_info("bout", if id == nil then "" else text_of(id), "lost") == true
	end,
	bout_tries = function(id: string?): number
		return tonumber(story_info("bout", if id == nil then "" else text_of(id), "tries")) or 0
	end,
	bout_opponent = function(): string
		return text_of(story_info("bout", "", "opponent"))
	end,
	bout_rules = function(): string
		return text_of(story_info("bout", "", "rules"))
	end,
	bout_can_again = function(): boolean
		return story_info("bout", "", "can_again") == true
	end,
	bout_fouls = function(): number
		return tonumber(story_info("bout", "", "fouls")) or 0
	end,
	-- Disguises (disguise.rs, Round 51): disguised() what the player wears to pass as someone
	-- else ("guard", "watch", "seal", "priest", "hood"; "" none), disguise_quality() how good
	-- (0 to 1), disguise_watch() whether it's the watch's colours, disguise_chances() the lies
	-- that will still hold in it (three to a wearing), disguise_seen_by() who saw through it.
	disguised = function(): string
		return text_of(story_info("disguise", nil, "on"))
	end,
	disguise_quality = function(): number
		return tonumber(story_info("disguise", nil, "quality")) or 0
	end,
	disguise_watch = function(): boolean
		return story_info("disguise", nil, "watch") == true
	end,
	disguise_chances = function(): number
		return tonumber(story_info("disguise", nil, "chances")) or 0
	end,
	disguise_seen_by = function(): string
		return text_of(story_info("disguise", nil, "seen_by"))
	end,
	-- Cases (case.rs, Round 52): crimes the watch didn't see done. case_open() the open case's
	-- id ("" none), case_held() who is held for it ("" nobody) and case_named_by() on whose
	-- word, case_what() / case_victim() / case_place() / case_hour() what was taken, from
	-- whom, where and when, case_due() hours until the court, case_clues() clues found,
	-- case_can_clear() whether the watch would let the held one go now (nobody stands by the
	-- naming, a clue clears them, another owned up), case_confessed() who owned up to the
	-- player, case_doubted() whether any witness took their account back, case_mine() whether
	-- it was the player's own crime.
	case_open = function(): string
		return text_of(story_info("case", nil, "open"))
	end,
	case_held = function(): string
		return text_of(story_info("case", nil, "held"))
	end,
	case_named_by = function(): string
		return text_of(story_info("case", nil, "named_by"))
	end,
	case_what = function(): string
		return text_of(story_info("case", nil, "what"))
	end,
	case_victim = function(): string
		return text_of(story_info("case", nil, "victim"))
	end,
	case_place = function(): string
		return text_of(story_info("case", nil, "place"))
	end,
	case_hour = function(): string
		return text_of(story_info("case", nil, "hour"))
	end,
	case_due = function(): number
		return tonumber(story_info("case", nil, "due")) or 0
	end,
	case_clues = function(): number
		return tonumber(story_info("case", nil, "clues")) or 0
	end,
	case_can_clear = function(): boolean
		return story_info("case", nil, "can_clear") == true
	end,
	case_confessed = function(): string
		return text_of(story_info("case", nil, "confessed"))
	end,
	case_doubted = function(): boolean
		return story_info("case", nil, "doubted") == true
	end,
	case_mine = function(): boolean
		return story_info("case", nil, "mine") == true
	end,
	-- case_by_fame(): the one held was named by common fame (Round 53), not a witness.
	case_by_fame = function(): boolean
		return story_info("case", nil, "by_fame") == true
	end,
	-- Words going round (rumour.rs, Round 53). Of a word, by its id (quest conditions):
	-- rumour_state("corwen_tin") "going", "dead", or "" before it starts; rumour_fame(id) whom
	-- it is common fame of now ("" nobody); rumour_source(id) whom the player traced it back
	-- to; rumour_exposed(id) whether the reeve was shown it came from spite; rumour_holders(id)
	-- how many hold it; rumour_reports(id) how many of good report say it of whom most say it
	-- of. Of everything: rumour_famous() whom something going round is common fame of,
	-- rumour_exposable() the spiteful tellers the player traced a word to ("" none) and
	-- rumour_exposable_why() why the first would say it. has_rpg(): the RPG game is running.
	rumour_state = function(id: string): string
		return text_of(story_info("rumour", text_of(id), "state"))
	end,
	rumour_fame = function(id: string): string
		return text_of(story_info("rumour", text_of(id), "fame"))
	end,
	rumour_source = function(id: string): string
		return text_of(story_info("rumour", text_of(id), "source"))
	end,
	rumour_exposed = function(id: string): boolean
		return story_info("rumour", text_of(id), "exposed") == true
	end,
	rumour_holders = function(id: string): number
		return tonumber(story_info("rumour", text_of(id), "holders")) or 0
	end,
	rumour_reports = function(id: string): number
		return tonumber(story_info("rumour", text_of(id), "reports")) or 0
	end,
	rumour_famous = function(): string
		return text_of(story_info("rumour", nil, "famous"))
	end,
	rumour_exposable = function(): string
		return text_of(story_info("rumour", nil, "exposable"))
	end,
	rumour_exposable_why = function(): string
		return text_of(story_info("rumour", nil, "exposable_why"))
	end,
	has_rpg = function(): boolean
		return has_api("rpg.give")
	end,
	-- Clearing a name (purge.rs, Round 54). Of a purgation by id (a fame case's id, or
	-- "purge_player"): purge_state(id) "open", "gathering", "swearing", "purged", "failed",
	-- "withdrawn" ("" none); purge_agreed(id) how many will swear; purge_need(id) how many it
	-- needs. penance_state(word) "due", "saying", "done", "refused" ("" none). Of the one open
	-- (or being sworn now): purge_open(), purge_for() who swears, purge_charge() to what,
	-- purge_need_words() / purge_agreed_words() / purge_sworn_words() ("four"), purge_where(),
	-- purge_when(), purge_me() whether it is the player's own; purge_said() what the penance
	-- unsays; purge_suable() whom a word's source could be put to penance ("" nobody);
	-- purge_penance_due() who does penance where and when ("" none).
	purge_state = function(id: string): string
		return text_of(story_info("purge", text_of(id), "state"))
	end,
	purge_agreed = function(id: string): number
		return tonumber(story_info("purge", text_of(id), "agreed")) or 0
	end,
	purge_need = function(id: string): number
		return tonumber(story_info("purge", text_of(id), "need")) or 0
	end,
	penance_state = function(word: string): string
		return text_of(story_info("purge", text_of(word), "penance"))
	end,
	purge_open = function(): boolean
		return story_info("purge", nil, "open") == true
	end,
	purge_for = function(): string
		return text_of(story_info("purge", nil, "for"))
	end,
	purge_charge = function(): string
		return text_of(story_info("purge", nil, "charge"))
	end,
	purge_need_words = function(): string
		return text_of(story_info("purge", nil, "need_words"))
	end,
	purge_agreed_words = function(): string
		return text_of(story_info("purge", nil, "agreed_words"))
	end,
	purge_sworn_words = function(): string
		return text_of(story_info("purge", nil, "sworn_words"))
	end,
	purge_where = function(): string
		return text_of(story_info("purge", nil, "where"))
	end,
	purge_when = function(): string
		return text_of(story_info("purge", nil, "when"))
	end,
	purge_me = function(): boolean
		return story_info("purge", nil, "me") == true
	end,
	purge_can_offer_me = function(): boolean
		return story_info("purge", nil, "can_offer_me") == true
	end,
	purge_said = function(): string
		return text_of(story_info("purge", nil, "said"))
	end,
	purge_suable = function(): string
		return text_of(story_info("purge", nil, "suable"))
	end,
	purge_penance_due = function(): string
		return text_of(story_info("purge", nil, "penance_due"))
	end,
	-- On the road (road.rs, Round 55), of the player: road_knows("halfbell") whether they have
	-- found the way there; letter_held() whether they hold a letter of conduct good now,
	-- letter_held_name() which, letter_until() how long it is good ("six days");
	-- passage_booked() whether they have passage on a cart, passage_to() where to,
	-- passage_leaves() when it leaves ("three o'clock in the afternoon"). The road sold (the
	-- last one sprung): sold_road() where to ("" none), sold_sprung() whether it is sprung and
	-- nobody named yet, sold_suspects() everyone the player told they were bound there
	-- ("Hild Saddler and Cobb Marsh"), sold_informer() who was named ("" nobody yet),
	-- sold_named_by() by whom, sold_loss() what the robbery that followed took (chits),
	-- sold_answered() how the one named answered for it: "held" for the court, "paid" the
	-- loss, "forgiven" ("" not yet).
	road_knows = function(id: string): boolean
		return story_info("road", text_of(id), "knows") == true
	end,
	letter_held = function(): boolean
		return story_info("road", nil, "letter_held") == true
	end,
	letter_held_name = function(): string
		return text_of(story_info("road", nil, "letter_name_held"))
	end,
	letter_until = function(): string
		return text_of(story_info("road", nil, "letter_until"))
	end,
	passage_booked = function(): boolean
		return story_info("road", nil, "booked") == true
	end,
	passage_to = function(): string
		return text_of(story_info("road", nil, "booked_to"))
	end,
	passage_leaves = function(): string
		return text_of(story_info("road", nil, "booked_leaves"))
	end,
	sold_road = function(): string
		return text_of(story_info("road", nil, "sold_to"))
	end,
	sold_sprung = function(): boolean
		return story_info("road", nil, "sprung") == true
	end,
	sold_suspects = function(): string
		return text_of(story_info("road", nil, "suspects"))
	end,
	sold_informer = function(): string
		return text_of(story_info("road", nil, "informer"))
	end,
	sold_named_by = function(): string
		return text_of(story_info("road", nil, "named_by"))
	end,
	sold_loss = function(): number
		return tonumber(story_info("road", nil, "loss")) or 0
	end,
	sold_answered = function(): string
		return text_of(story_info("road", nil, "answered"))
	end,
	-- Market day (fair.rs, Round 56), of the player and the market: can_weigh() whether they
	-- have something bought at a market that the assize sets, not yet weighed, weigh_item()
	-- what ("a loaf"); fair_weighed() the last weighing ("short", "full"), fair_weighs() how it
	-- weighed ("three-quarters of the assize"), fair_assize() what it should ("two pounds"),
	-- short_seller() who sold it; can_plead_short() / can_plead_forestall() whether there is a
	-- plea to bring; forestaller(), forestalled_goods(), forestalled_at() the deal they saw on
	-- the road. The plea before the market court now (else the last): plea_open(), plea_due()
	-- ("ten o'clock in the morning"), plea_kind() ("short_weight", "forestalling"),
	-- plea_defendant(), plea_plaintiff() ("you"), plea_what() ("a loaf"), plea_judges() and
	-- plea_witnesses() ("Hild Saddler and Merrit Penn"), plea_proved(), plea_sentence()
	-- ("amerced", "pillory", "barred", "forfeit", "plaintiff_amerced", "agreed"),
	-- plea_sentence_words() ("a first fault: amerced 4 chits, paid to you"), plea_fine(),
	-- plea_fault() (the defendant's nth). market_name(), market_bell() its hour in words.
	can_weigh = function(): boolean
		return story_info("fair", nil, "can_weigh") == true
	end,
	weigh_item = function(): string
		return text_of(story_info("fair", nil, "weigh_item"))
	end,
	fair_weighed = function(): string
		return text_of(story_info("fair", nil, "weighed"))
	end,
	fair_weighs = function(): string
		return text_of(story_info("fair", nil, "weighs"))
	end,
	fair_assize = function(): string
		return text_of(story_info("fair", nil, "assize"))
	end,
	short_seller = function(): string
		return text_of(story_info("fair", nil, "short_seller"))
	end,
	can_plead_short = function(): boolean
		return story_info("fair", nil, "can_plead_short") == true
	end,
	can_plead_forestall = function(): boolean
		return story_info("fair", nil, "can_plead_forestall") == true
	end,
	forestaller = function(): string
		return text_of(story_info("fair", nil, "forestaller"))
	end,
	forestalled_goods = function(): string
		return text_of(story_info("fair", nil, "goods"))
	end,
	forestalled_at = function(): string
		return text_of(story_info("fair", nil, "forestalled_at"))
	end,
	plea_open = function(): boolean
		return story_info("fair", nil, "plea_open") == true
	end,
	plea_due = function(): string
		return text_of(story_info("fair", nil, "plea_due"))
	end,
	plea_kind = function(): string
		return text_of(story_info("fair", nil, "plea_kind"))
	end,
	plea_defendant = function(): string
		return text_of(story_info("fair", nil, "defendant"))
	end,
	plea_plaintiff = function(): string
		return text_of(story_info("fair", nil, "plaintiff"))
	end,
	plea_what = function(): string
		return text_of(story_info("fair", nil, "what"))
	end,
	plea_judges = function(): string
		return text_of(story_info("fair", nil, "judges"))
	end,
	plea_witnesses = function(): string
		return text_of(story_info("fair", nil, "witnesses"))
	end,
	plea_sentence = function(): string
		return text_of(story_info("fair", nil, "sentence"))
	end,
	plea_sentence_words = function(): string
		return text_of(story_info("fair", nil, "sentence_words"))
	end,
	plea_fine = function(): number
		return tonumber(story_info("fair", nil, "fine")) or 0
	end,
	plea_fault = function(): number
		return tonumber(story_info("fair", nil, "fault")) or 0
	end,
	plea_proved = function(): boolean
		return story_info("fair", nil, "proved") == true
	end,
	market_name = function(): string
		return text_of(story_info("fair", nil, "market_name"))
	end,
	market_bell = function(): string
		return text_of(story_info("fair", nil, "bell"))
	end,
	-- The plea about the last purchase weighed short (short_plea(): "" none, "summoned",
	-- "sitting", "saying", "heard", "agreed"; short_sentence()), and about the last deal the
	-- player saw on the road (forestall_plea(), forestall_sentence()).
	short_plea = function(): string
		return text_of(story_info("fair", nil, "short_plea"))
	end,
	short_sentence = function(): string
		return text_of(story_info("fair", nil, "short_sentence"))
	end,
	forestall_plea = function(): string
		return text_of(story_info("fair", nil, "forestall_plea"))
	end,
	forestall_sentence = function(): string
		return text_of(story_info("fair", nil, "forestall_sentence"))
	end,
	-- Whether the RPG has a rule: rpg_has("buy_home") (`rpg.buy_home`).
	rpg_has = function(name: string): boolean
		return has_api("rpg." .. text_of(name))
	end,
	-- The story event being handled (in start_on and on conditions): event("target"),
	-- event() for its kind.
	event = function(field: string?): any
		if CURRENT_EVENT == nil then
			return nil
		end
		local f = if field == nil then "kind" else text_of(field)
		local v = CURRENT_EVENT[f]
		if v == nil and type(CURRENT_EVENT.data) == "table" then
			v = CURRENT_EVENT.data[f]
		end
		return v
	end,
	-- Places: whether the player has been to one, is in one now.
	visited_place = function(id: string): boolean
		return story_info("visited", text_of(id)) == true
	end,
	inside = function(id: string): boolean
		return story_info("inside", text_of(id)) == true
	end,
	-- The story clock, game hours.
	hours = function(): number
		return story_info("hours") :: number
	end,
	-- The hour of the day, 0..24 (12.5 is half past noon).
	hour = function(): number
		return story_info("hour") :: number
	end,
	-- Who died (by name; "Bandit*" matches any name that starts so): dead("Kit Fenn"),
	-- count_dead("Sheepfold wolf*") >= 2. alive: someone of that name is about and not dead.
	dead = function(name: string): boolean
		return story_info("dead", resolve_name(text_of(name))) == true
	end,
	-- Whether a story event of that kind happened by, to or at them: happened("surrender",
	-- "Old Sorrel"), happened("room_flashover", "tavern.common") (kept in the save).
	happened = function(kind: string, who: string): boolean
		return story_info("happened", text_of(kind), resolve_name(text_of(who))) == true
	end,
	count_dead = function(name: string): number
		return story_info("count_dead", resolve_name(text_of(name))) :: number
	end,
	alive = function(name: string): boolean
		return story_info("alive", resolve_name(text_of(name))) == true
	end,
	count_alive = function(name: string): number
		return story_info("count_alive", resolve_name(text_of(name))) :: number
	end,
	-- Whether someone ("player" for the player) is in a place (its room, or its radius):
	-- at_place("Cellar rat", "tavern.coal_store").
	at_place = function(name: string, place: string): boolean
		return story_info("at_place", resolve_name(text_of(name)), resolve_name(text_of(place))) == true
	end,
}

-- `dialogue` is the UI module's namespace when it is there (dialogue.state, dialogue.next...).
local D = dialogue
if D == nil then
	D = {}
	dialogue = D
end
-- How each speaker shows in the conversation screen: { title, portrait, side, color }.
D.speakers = {}
-- The player's replies: { name, portrait }.
D.player = { name = "You" }
-- Commands for every conversation: `dialogue.commands.shake = function(strength) ... end`
-- runs `<<shake 2>>`. Return a function to make the conversation wait until it returns true.
D.commands = {}
-- Functions for conditions and text: `dialogue.functions.gold = function() ... end` makes
-- `{gold()}` and `<<if gold() > 3>>` work.
D.functions = {}
-- Skill checks (`#check:persuade:8` on an option). `dialogue.checks.skill = function(name,
-- chooser) return ... end` gives the chooser's skills (facts `$skill_<name>` otherwise);
-- `dialogue.checks.bonuses = function(skill, chooser) return { { 2, "Watch colours" } } end`
-- adds a game's own; `dialogue.checks.next = true` (or false) decides the next check, for
-- tests.
D.checks = {}

-- How checks roll: `dialogue.settings({ dice = "d20", difficulty = "easy", luck = false })`
-- (any of them); returns them all.
function D.settings(t: any?): any
	if t ~= nil then
		settings_set(t)
	end
	return settings_now()
end

-- The speaker-aware yarn functions of the fence, and what each asks the law.
local FENCE_ASKS: { [string]: string } = {
	fence_known = "fence_known",
	fence_trusted = "fence_trusted",
	fence_wary = "fence_wary",
	hot_goods = "hot",
	hot_days = "hot_days",
	returnable = "returnable",
	return_reward = "return_reward",
}

-- Robbed on the road (Round 49), of the speaker.
local ROBBED_ASKS: { [string]: string } = {
	robbed_me = "robbed_me",
	took_from_me = "took_from_me",
	buy_back_price = "buy_back",
	can_buy_back = "can_buy_back",
}

-- The RPG's slug of a name, as its facts are keyed: "Old Sorrel" -> "old_sorrel".
local function name_slug(name: string): string
	local s = string.lower(name)
	if string.sub(s, 1, 4) == "the " then
		s = string.sub(s, 5)
	end
	s = string.gsub(s, "[^%w]+", "_")
	s = string.gsub(s, "^_+", "")
	s = string.gsub(s, "_+$", "")
	return s
end

-- Disguises (Round 51), of the speaker.
local DISGUISE_ASKS: { [string]: string } = {
	sees_through = "sees_through",
	one_of_us = "one_of_us",
	talked_past = "talked_past",
	suspects_me = "suspects",
}

-- Cases (Round 52), of the speaker: what is a string, a number or true/false.
local CASE_ASKS: { [string]: string } = {
	case_witness = "witness",
	case_names = "names",
	case_saw = "saw",
	case_from = "from",
	case_from_m = "from_m",
	case_lux = "lux",
	case_at_hour = "at_hour",
	case_broken = "broken",
	case_face_seen = "face_seen",
	case_grudge = "grudge",
	case_was_asked = "asked",
	case_withdrawn = "withdrawn",
	case_afraid = "afraid",
	case_kin_held = "kin_held",
	case_is_held = "is_held",
	case_caught_out = "caught_out",
	case_owned_up = "owned_up",
}
local CASE_TEXT: { [string]: boolean } = {
	names = true,
	saw = true,
	from = true,
	at_hour = true,
	grudge = true,
}
local CASE_NUMBER: { [string]: boolean } = { from_m = true, lux = true, broken = true }

-- Words going round (Round 53), of the speaker: what is a string, a number or true/false.
local RUMOUR_ASKS: { [string]: string } = {
	rumour_heard = "heard",
	rumour_about_me = "about_me",
	rumour_says = "says",
	rumour_says_cap = "says_cap",
	rumour_phrase = "phrase",
	rumour_subject = "subject",
	rumour_title = "title",
	rumour_via = "via",
	rumour_from_talk = "from_talk",
	rumour_from_me = "from_me",
	rumour_is_source = "source",
	rumour_spite = "spite",
	rumour_hops = "hops",
	rumour_set_right = "right",
	rumour_was_asked = "asked",
	rumour_kin = "kin",
	rumour_is_fame = "fame",
	rumour_spite_behind = "spite_behind",
	rumour_gossip = "gossip",
	rumour_news = "news_for",
}
local RUMOUR_TEXT: { [string]: boolean } = {
	says = true,
	says_cap = true,
	phrase = true,
	subject = true,
	title = true,
	via = true,
	spite = true,
	spite_behind = true,
	gossip = true,
	news_for = true,
}

-- Clearing a name (Round 54), of the speaker: what is a string or true/false.
local PURGE_ASKS: { [string]: string } = {
	purge_accused = "accused",
	purge_asked = "asked",
	purge_will = "will",
	purge_why = "why",
	purge_grudge = "grudge",
	purge_ask_again = "ask_again",
}

-- Companions' talk (Round 54), of the speaker: what is a string, a number or true/false.
local COMPANION_ASKS: { [string]: string } = {
	hireable = "hireable",
	hire_kind = "kind",
	hire_wage = "wage",
	hire_can = "can",
	hire_cause = "cause",
	in_my_party = "in_party",
	approval = "approval",
	approval_tier = "tier",
	wage_days_paid = "days_paid",
	wage_owed = "due",
	companion_deed = "deed",
	companion_deed_words = "deed_words",
	companion_delta = "delta",
	companion_why = "why",
	companion_wage_due = "wage_due",
}
local COMPANION_TEXT = { kind = true, cause = true, tier = true, deed = true, deed_words = true, why = true }
local COMPANION_NUMBER = { wage = true, approval = true, days_paid = true, delta = true, wage_due = true }

-- On the road (Round 55), of the speaker: what is a string, a number or true/false.
local ROAD_ASKS: { [string]: string } = {
	way_name = "way_name",
	way_words = "way_words",
	way_knows = "way_knows",
	way_who = "way_who",
	way_coin = "way_coin",
	cart_to = "cart_to",
	cart_from = "cart_from",
	cart_fee = "cart_fee",
	cart_leaves = "cart_leaves",
	cart_master = "cart_master",
	cart_booked = "cart_booked",
	letter_sells = "letter_sells",
	letter_name = "letter_name",
	letter_fee = "letter_fee",
	letter_days = "letter_days",
	letter_owed = "letter_owed",
	letter_owed_chits = "letter_owed_chits",
	band_sold = "band_sold",
	band_road = "sold_to",
	sold_me_out = "is_informer",
	informer_loss = "loss",
	informer_named_by = "named_by",
	asks_bound = "asker",
	told_bound = "told_to",
}
local ROAD_TEXT = {
	way_name = true,
	way_words = true,
	way_who = true,
	cart_to = true,
	cart_from = true,
	cart_leaves = true,
	letter_name = true,
	sold_to = true,
	named_by = true,
	told_to = true,
}
local ROAD_NUMBER = { way_coin = true, cart_fee = true, letter_fee = true, letter_days = true, letter_owed_chits = true, loss = true }

-- Market day (Round 56), of the speaker.
local FAIR_ASKS: { [string]: string } = {
	is_steward = "is_steward",
	pleaded_against = "pleaded_against",
	can_agree = "can_agree",
	sold_short = "sold_short",
	forestalled_seen = "forestalled",
	bargain_saved = "saved",
	bargains = "bargains",
	shop_shut = "shut",
	shop_opens = "opens",
	market_barred = "barred",
	in_pillory = "in_pillory",
	market_faults = "faults",
}
local FAIR_TEXT = { opens = true }
local FAIR_NUMBER = { saved = true, bargains = true, faults = true }

local DEAD_ASKS: { [string]: string } = {
	slain = "slain",
	wergild = "wergild",
	can_pay_wergild = "can_pay_wergild",
	mourning = "mourning",
	mourned = "mourned",
	killed_their_kin = "killed_kin",
	buried = "buried",
}

-- The lodge (Round 57, guild.rs), of the player and the first lodge: lodge_rank() ("",
-- "apprentice", "journeyman", "member", "master"), lodge_name(), lodge_fee() (the freedom by
-- redemption), lodge_vouch_need(), lodge_vouched(); test_item() / test_quality() the
-- journeyman's piece, piece_item() / piece_quality() the masterpiece, has_test_piece() /
-- has_masterpiece() whether the player holds one of their own make, test_asked(),
-- test_missed() (questions missed), piece_need() (the quality wanted now), lodge_retry() /
-- lodge_tries(); the piece before the wardens (else the last): exam_on(), exam_kind(),
-- exam_item(), exam_quality(), exam_need(), exam_passed(); blank_owed() / blank_fine() /
-- blank_merchant() for blank work; dues_owed(), lodge_quarterage(), relief_owed(), relief_no()
-- ("folly", "fourth"), relief_left(), freedom_lost() ("dues"); the contract taken (else the
-- next posted): order_open(), order_taken(), order_words(), order_who(), order_due(),
-- order_quality(), order_pays(); search_day() ("tomorrow at ten o'clock in the morning"),
-- searching(), search_who() (whose shop now); the false work searched now (else the one the
-- player knows of): false_maker(), false_what(), false_state() ("bought", "named", "told",
-- "found", "burnt"), false_flaw(), false_seller(), false_faults().
local GUILD_GLOBAL: { [string]: { string } } = {
	lodge_rank = { "rank", "t" },
	lodge_name = { "lodge_name", "t" },
	lodge_fee = { "fee", "n" },
	lodge_vouch_need = { "vouch_need", "n" },
	lodge_vouched = { "vouched", "n" },
	test_item = { "test_item", "t" },
	test_quality = { "test_quality", "t" },
	piece_item = { "piece_item", "t" },
	piece_quality = { "piece_quality", "t" },
	has_test_piece = { "has_test", "b" },
	has_masterpiece = { "has_piece", "b" },
	test_asked = { "asked", "b" },
	test_missed = { "missed", "n" },
	piece_need = { "need", "t" },
	lodge_retry = { "retry", "n" },
	lodge_tries = { "tries", "n" },
	exam_kind = { "exam_kind", "t" },
	exam_item = { "exam_item", "t" },
	exam_quality = { "exam_quality", "t" },
	exam_need = { "exam_need", "t" },
	exam_passed = { "exam_passed", "b" },
	exam_on = { "exam_on", "b" },
	blank_owed = { "blank_owed", "b" },
	blank_fine = { "blank_fine", "n" },
	blank_merchant = { "blank_merchant", "t" },
	dues_owed = { "dues_owed", "n" },
	lodge_quarterage = { "dues", "n" },
	relief_owed = { "relief_owed", "n" },
	relief_no = { "relief_no", "t" },
	relief_left = { "relief_left", "n" },
	freedom_lost = { "lost", "t" },
	order_open = { "order_open", "b" },
	order_taken = { "order_taken", "b" },
	order_words = { "order_words", "t" },
	order_who = { "order_who", "t" },
	order_due = { "order_due", "t" },
	order_quality = { "order_quality", "t" },
	order_pays = { "order_pays", "n" },
	search_day = { "search_day", "t" },
	searching = { "searching", "b" },
	search_who = { "search_who", "t" },
	false_maker = { "false_maker", "t" },
	false_what = { "false_what", "t" },
	false_state = { "false_state", "t" },
	false_flaw = { "false_flaw", "t" },
	false_seller = { "false_seller", "t" },
	false_faults = { "false_faults", "n" },
}

-- Of the speaker: is_warden(), is_member(), vouch_why() ("" they will; stranger, blank,
-- foreign, vouched), vouched_for(), sold_false() (sold the player the false work),
-- kin_of_maker(), order_mine() (they wait for the contract the player took), can_deliver(),
-- bought_blank() (bought the player's blank work, unpaid), searched_clean().
local GUILD_ASKS: { [string]: { string } } = {
	is_warden = { "is_warden", "b" },
	is_member = { "is_member", "b" },
	vouch_why = { "vouch_why", "t" },
	vouched_for = { "vouched_for", "b" },
	sold_false = { "sold_false", "b" },
	kin_of_maker = { "kin_of_maker", "b" },
	order_mine = { "order_mine", "b" },
	can_deliver = { "can_deliver", "b" },
	bought_blank = { "bought_blank", "b" },
	searched_clean = { "clean", "b" },
}

-- The reeve's chase (Round 58, chase.rs), of the player and the first chase: chase_name(),
-- chase_lord(), chase_keeper(), in_chase(), fence_month() (the fortnight either side of
-- Midsummer); the player's attachment (else the last talked of): chase_attached(),
-- chase_how() ("bloody hand", "back-bear", "named at the inquest", "owned up"),
-- pledges_need(), pledges_have(), pledges_short(), chase_court_hour() ("at noon"),
-- chase_offence(), chase_verdict() ("", "amerced", "cleared", "not_proved", "held"),
-- chase_fine(), chase_owed() (amerced in their absence), chase_accused() ("you" or a name),
-- chase_witness(); the lord's leave: leave_left(), leave_told(); the inquest going (else the
-- last): inquest_on(), inquest_hour(), inquest_named(), inquest_named_by(), inquest_told()
-- ("saw", "trail", "bought"), inquest_absent() (townships that sent nobody), absent_fine();
-- the kill talked of: chase_beast() ("a deer"), kill_hour(), kill_who(); the poacher:
-- poacher(), saw_poacher(), trail_followed(), bought_venison(), told_poacher(), can_tell(),
-- poach_proof() ("saw", "trail", "bought", ""), venison_price(); chase_poor() (who the flesh
-- of a found kill goes to).
local CHASE_GLOBAL: { [string]: { string } } = {
	chase_name = { "chase_name", "t" },
	chase_lord = { "lord", "t" },
	chase_keeper = { "keeper", "t" },
	in_chase = { "in_chase", "b" },
	fence_month = { "fence", "b" },
	chase_attached = { "attached", "b" },
	chase_how = { "how", "t" },
	pledges_need = { "pledges_need", "n" },
	pledges_have = { "pledges_have", "n" },
	pledges_short = { "pledges_short", "n" },
	chase_court_hour = { "court_hour", "t" },
	chase_offence = { "offence", "n" },
	chase_verdict = { "verdict", "t" },
	chase_fine = { "fine", "n" },
	chase_owed = { "owed", "n" },
	chase_accused = { "accused", "t" },
	chase_witness = { "witness", "t" },
	leave_left = { "leave_left", "n" },
	leave_told = { "leave_told", "b" },
	inquest_on = { "inquest_on", "b" },
	inquest_hour = { "inquest_hour", "t" },
	inquest_named = { "named", "t" },
	inquest_named_by = { "named_by", "t" },
	inquest_told = { "told", "t" },
	inquest_absent = { "absent", "t" },
	absent_fine = { "absent_fine", "n" },
	chase_beast = { "beast", "t" },
	kill_hour = { "kill_hour", "t" },
	kill_who = { "kill_who", "t" },
	poacher = { "poacher", "t" },
	saw_poacher = { "saw_poacher", "b" },
	trail_followed = { "trail_followed", "b" },
	bought_venison = { "bought_venison", "b" },
	told_poacher = { "told_poacher", "b" },
	can_tell = { "can_tell", "b" },
	poach_proof = { "proof", "t" },
	venison_price = { "venison_price", "n" },
	chase_poor = { "poor", "t" },
}

-- Of the speaker: is_keeper(), is_lord(), pledge_why() ("" they will; none, pledged,
-- officer, dead, witness, stranger), pledged_for(), is_poacher(), sells_venison(),
-- saw_kill() (near enough to see the last kill).
local CHASE_ASKS: { [string]: { string } } = {
	is_keeper = { "is_keeper", "b" },
	is_lord = { "is_lord", "b" },
	pledge_why = { "pledge_why", "t" },
	pledged_for = { "pledged", "b" },
	is_poacher = { "is_poacher", "b" },
	sells_venison = { "sells_venison", "b" },
	saw_kill = { "saw_kill", "b" },
}

-- Strangers (Round 59, stranger.rs): stranger() whether the player is a stranger nobody
-- received yet, stranger_host() who answers for them (""), stranger_how() how they came
-- to (third_night, asked, offered), stranger_received(),
-- stranger_nights() nights in a row under the roof they slept under last, unanswered() a
-- stranger nobody answers for, arrived_hours() game hours since they came, working() /
-- work_done() their work for their keep begun / an hour of it done, letter_from() where the
-- letter they carried came from.
local STRANGER_GLOBAL: { [string]: { string } } = {
	stranger = { "stranger", "b" },
	stranger_host = { "stranger_host", "t" },
	stranger_how = { "stranger_how", "t" },
	stranger_received = { "stranger_received", "b" },
	stranger_nights = { "stranger_nights", "n" },
	unanswered = { "unanswered", "b" },
	arrived_hours = { "arrived_hours", "n" },
	working = { "working", "b" },
	work_done = { "work_done", "b" },
	letter_from = { "letter_from", "t" },
}

-- Of the speaker: keeps_roof() whether they keep a house that takes guests, roof_kind()
-- (inn, stable, shrine, home, farm, lockup), host_why() why they won't answer for the player
-- ("" they will; stranger, grudge, distrust, refused, turned_out, hosted, hosting,
-- not_stranger), is_host() whether they answer for the player, nights_here().
local STRANGER_ASKS: { [string]: { string } } = {
	keeps_roof = { "keeps_roof", "b" },
	roof_kind = { "roof_kind", "t" },
	host_why = { "host_why", "t" },
	is_host = { "is_host", "b" },
	nights_here = { "nights_here", "n" },
}

-- The toll book (Round 60, warrant.rs): toll_goods() the first goods the book prices that
-- the player carries (in words; toll_item() its id), toll_price() what its buyer gives
-- through the book, toll_buyer(), toll_fence() and toll_fence_price() (a third, no questions),
-- warrant_how() how the player's goods would be warranted now (known, vouched, "" nobody),
-- toll_voucher() who'd warrant them, toll_refused() the goods last refused; of the last entry
-- vouched back along the book: toll_traced() what, toll_seller() its seller, toll_named() who
-- it names in the end (a fence names who sold to them; "you" for the player),
-- toll_traced_voucher(), toll_traced_buyer(), toll_charged().
local WARRANT_GLOBAL: { [string]: { string } } = {
	toll_goods = { "toll_goods", "t" },
	toll_item = { "toll_item", "t" },
	toll_price = { "toll_price", "n" },
	toll_buyer = { "toll_buyer", "t" },
	toll_fence = { "toll_fence", "t" },
	toll_fence_price = { "toll_fence_price", "n" },
	warrant_how = { "warrant_how", "t" },
	toll_voucher = { "toll_voucher", "t" },
	toll_refused = { "toll_refused", "t" },
	toll_entries = { "toll_entries", "n" },
	toll_traced = { "toll_traced", "t" },
	toll_seller = { "toll_seller", "t" },
	toll_named = { "toll_named", "t" },
	toll_traced_voucher = { "toll_traced_voucher", "t" },
	toll_traced_buyer = { "toll_traced_buyer", "t" },
	toll_charged = { "toll_charged", "b" },
}

-- Of the speaker: is_toll_keeper() whether they keep a market's toll book, is_toll_fence()
-- whether they buy what the book won't, warrant_why() why they won't warrant the player's
-- goods ("" they will; known, keeper, fence, stranger, grudge, vouching), toll_bought() what
-- the book says they bought last ("" nothing).
local WARRANT_ASKS: { [string]: { string } } = {
	is_toll_keeper = { "is_toll_keeper", "b" },
	is_toll_fence = { "is_toll_fence", "b" },
	warrant_why = { "warrant_why", "t" },
	toll_bought = { "toll_bought", "t" },
}

-- Fish days (Round 61, fish.rs): fish_day() whether today is one, fish_weekday(), fish_fresh()
-- the freshest catch the player carries (in words; "" none), fish_stale() a stale one,
-- fish_carried() how many, fish_refused() why a buyer last wouldn't (stale, none),
-- fish_taken_words() the fish a keeper saw taken without leave, fish_fine(), fish_sold_count()
-- and fish_sold_chits() of the last sale; rent_words() ("a stick of eels"), rent_count(),
-- rent_has(), rent_short_by(), rent_paid(), rent_short(), rent_due(), rent_item_carried();
-- kiddle_standing(), kiddle_found(), kiddle_how(), kiddle_builder(), kiddle_words().
local FISH_GLOBAL: { [string]: { string } } = {
	fish_day = { "fish_day", "b" },
	fish_weekday = { "fish_weekday", "t" },
	fish_fresh = { "fish_fresh", "t" },
	fish_stale = { "fish_stale", "t" },
	fish_carried = { "fish_carried", "n" },
	fish_refused = { "fish_refused", "t" },
	fish_taken_words = { "fish_taken_words", "t" },
	fish_fine = { "fish_fine", "n" },
	fish_sold_count = { "fish_sold_count", "n" },
	fish_sold_chits = { "fish_sold_chits", "n" },
	rent_words = { "rent_words", "t" },
	rent_count = { "rent_count", "n" },
	rent_has = { "rent_has", "n" },
	rent_short_by = { "rent_short_by", "n" },
	rent_paid = { "rent_paid", "b" },
	rent_short = { "rent_short", "b" },
	rent_due = { "rent_due", "t" },
	rent_item_carried = { "rent_item_carried", "n" },
	kiddle_standing = { "kiddle_standing", "b" },
	kiddle_found = { "kiddle_found", "b" },
	kiddle_how = { "kiddle_how", "t" },
	kiddle_builder = { "kiddle_builder", "t" },
	kiddle_words = { "kiddle_words", "t" },
}

-- Of the speaker: is_fish_buyer(), is_water_keeper(), is_water_lord(), is_rent_payer(),
-- is_kiddle_builder(), is_grumbler(), fish_price() what they'd give for the player's freshest
-- catch now, fish_wants() how many they take today, saw_fish_taken() whether they saw the
-- player take from their water (not answered for), fish_leave_fee(), has_fish_leave().
local FISH_ASKS: { [string]: { string } } = {
	is_fish_buyer = { "is_fish_buyer", "b" },
	is_water_keeper = { "is_water_keeper", "b" },
	is_water_lord = { "is_water_lord", "b" },
	is_rent_payer = { "is_rent_payer", "b" },
	is_kiddle_builder = { "is_kiddle_builder", "b" },
	is_grumbler = { "is_grumbler", "b" },
	fish_price = { "fish_price", "n" },
	fish_wants = { "fish_wants", "n" },
	saw_fish_taken = { "saw_fish_taken", "b" },
	fish_leave_fee = { "fish_leave_fee", "n" },
	has_fish_leave = { "has_fish_leave", "b" },
}

-- Bones at the inns' tables (Round 62, bones.rs): bones_stranger() whether the player is a
-- stranger nobody received yet, bones_brought() whether the taker brought them to a table,
-- bones_taker() and bones_dicer() the crooked pair, bones_table_words(), bones_first_stake();
-- bones_games(), bones_last_with(), bones_last_won(), bones_last_stake(); bones_run_with() the
-- last player the player lost a run to, bones_run_n(), bones_run_lost(); bones_cause_with()
-- whom the watch would seize the dice of, bones_cause() why (run, refused, ""), bones_held()
-- whose dice the player holds (lifted); of the last
-- trial: bones_verdict() (false, fair), bones_tried_who(), bones_trial_n(), bones_trial_die(),
-- bones_trial_ones(), bones_trial_again() (the false die thrown again), bones_trial_fair_ones(),
-- bones_trial_by(); bones_court_due(),
-- bones_court_who(), bones_paid_back(), bones_pillory_days(), bones_bar_days(),
-- bones_taker_fine(), bones_taker_named(); bones_master(), bones_master_heard(),
-- bones_promised(), bones_master_twice().
local BONES_GLOBAL: { [string]: { string } } = {
	bones_stranger = { "bones_stranger", "b" },
	bones_brought = { "bones_brought", "b" },
	bones_taker = { "bones_taker", "t" },
	bones_dicer = { "bones_dicer", "t" },
	bones_table_words = { "bones_table_words", "t" },
	bones_first_stake = { "bones_first_stake", "n" },
	bones_games = { "bones_games", "n" },
	bones_last_with = { "bones_last_with", "t" },
	bones_last_won = { "bones_last_won", "b" },
	bones_last_stake = { "bones_last_stake", "n" },
	bones_run_with = { "bones_run_with", "t" },
	bones_run_n = { "bones_run_n", "n" },
	bones_run_lost = { "bones_run_lost", "n" },
	bones_cause_with = { "bones_cause_with", "t" },
	bones_cause = { "bones_cause", "t" },
	bones_held = { "bones_held", "t" },
	bones_verdict = { "bones_verdict", "t" },
	bones_tried_who = { "bones_tried_who", "t" },
	bones_trial_n = { "bones_trial_n", "n" },
	bones_trial_die = { "bones_trial_die", "n" },
	bones_trial_ones = { "bones_trial_ones", "n" },
	bones_trial_again = { "bones_trial_again", "n" },
	bones_trial_fair_ones = { "bones_trial_fair_ones", "n" },
	bones_trial_by = { "bones_trial_by", "t" },
	bones_court_due = { "bones_court_due", "t" },
	bones_court_who = { "bones_court_who", "t" },
	bones_paid_back = { "bones_paid_back", "n" },
	bones_pillory_days = { "bones_pillory_days", "n" },
	bones_bar_days = { "bones_bar_days", "n" },
	bones_taker_fine = { "bones_taker_fine", "n" },
	bones_taker_named = { "bones_taker_named", "b" },
	bones_master = { "bones_master", "t" },
	bones_master_heard = { "bones_master_heard", "b" },
	bones_promised = { "bones_promised", "b" },
	bones_master_twice = { "bones_master_twice", "b" },
}

-- Of the speaker: is_bones_keeper() (keeps a table), is_bones_taker(), is_bones_watch(),
-- is_bones_master(), is_bones_dicer() (plays Bones), bones_lost_to_me() what the player lost
-- to them, bones_in_a_row_me(), bones_refused_me() whether they wouldn't show their dice,
-- dice_taken_me(), dice_tried_me() (false, fair, ""), bones_charged_me(),
-- bones_sentenced_me(), bones_cause_me() (run, refused, "").
local BONES_ASKS: { [string]: { string } } = {
	is_bones_keeper = { "is_bones_keeper", "b" },
	is_bones_taker = { "is_bones_taker", "b" },
	is_bones_watch = { "is_bones_watch", "b" },
	is_bones_master = { "is_bones_master", "b" },
	is_bones_dicer = { "is_bones_dicer", "b" },
	bones_lost_to_me = { "bones_lost_to_me", "n" },
	bones_in_a_row_me = { "bones_in_a_row_me", "n" },
	bones_refused_me = { "bones_refused_me", "b" },
	dice_taken_me = { "dice_taken_me", "b" },
	dice_tried_me = { "dice_tried_me", "t" },
	bones_charged_me = { "bones_charged_me", "b" },
	bones_sentenced_me = { "bones_sentenced_me", "b" },
	bones_cause_me = { "bones_cause_me", "t" },
}

-- The healer's hands and the beast in the lanes (Round 63, sick.rs). Of the healer's last look
-- (<<sick_look>>): sick_found(), sick_names() what shows, sick_hidden() what hasn't shown yet,
-- sick_relapse() what came back since they mended it (mended again for nothing), sick_blood()
-- what's in the blood (no healer's), sick_beast(), sick_thirst(), sick_other() what wants its
-- own cure and sick_other_cure() that cure, sick_can_mend(), sick_price(), sick_half(),
-- sick_have(), sick_refused() and sick_why() (the Hollowed), sick_poor() (mended for nothing),
-- sick_can_half() (on trust), sick_cheated(), sick_owes(), sick_credit_days(), sick_due();
-- the last cure: sick_cured_names(), sick_last_paid(), sick_last_owed(), sick_healer().
-- The beast: sick_beast_fresh() (a night told in the last two days), sick_night_place(),
-- sick_night_witness(), sick_night_saw(), sick_hunt_up(), sick_hunt_purse(), sick_hunt_houses(),
-- sick_hunt_nights() left, sick_hunt_all(), sick_beast_slain(), sick_hunt_paid(), sick_named(),
-- sick_named_by(), sick_silence_price(); the marks: sick_bitten(), sick_bites(); sick_reeve().
local SICK_GLOBAL: { [string]: { string } } = {
	sick_found = { "sick_found", "b" },
	sick_names = { "sick_names", "t" },
	sick_hidden = { "sick_hidden", "t" },
	sick_relapse = { "sick_relapse", "t" },
	sick_blood = { "sick_blood", "t" },
	sick_beast = { "sick_beast", "b" },
	sick_thirst = { "sick_thirst", "b" },
	sick_other = { "sick_other", "t" },
	sick_other_cure = { "sick_other_cure", "t" },
	sick_can_mend = { "sick_can_mend", "b" },
	sick_price = { "sick_price", "n" },
	sick_half = { "sick_half", "n" },
	sick_have = { "sick_have", "n" },
	sick_refused = { "sick_refused", "b" },
	sick_why = { "sick_why", "t" },
	sick_poor = { "sick_poor", "b" },
	sick_can_half = { "sick_can_half", "b" },
	sick_cheated = { "sick_cheated", "b" },
	sick_owes = { "sick_owes", "n" },
	sick_credit_days = { "sick_credit_days", "n" },
	sick_due = { "sick_due", "t" },
	sick_cured_names = { "sick_cured_names", "t" },
	sick_last_paid = { "sick_last_paid", "n" },
	sick_last_owed = { "sick_last_owed", "n" },
	sick_healer = { "sick_healer", "t" },
	sick_beast_fresh = { "sick_beast_fresh", "b" },
	sick_night_place = { "sick_night_place", "t" },
	sick_night_witness = { "sick_night_witness", "t" },
	sick_night_saw = { "sick_night_saw", "n" },
	sick_hunt_up = { "sick_hunt_up", "b" },
	sick_hunt_purse = { "sick_hunt_purse", "n" },
	sick_hunt_houses = { "sick_hunt_houses", "n" },
	sick_hunt_nights = { "sick_hunt_nights", "n" },
	sick_hunt_all = { "sick_hunt_all", "n" },
	sick_beast_slain = { "sick_beast_slain", "b" },
	sick_hunt_paid = { "sick_hunt_paid", "b" },
	sick_named = { "sick_named", "b" },
	sick_named_by = { "sick_named_by", "t" },
	sick_silence_price = { "sick_silence_price", "n" },
	sick_bitten = { "sick_bitten", "t" },
	sick_bites = { "sick_bites", "n" },
	sick_reeve = { "sick_reeve", "t" },
}

-- Of the speaker: is_healer(), is_sick_reeve(), is_sick_crier(), is_sick_watch(),
-- sick_saw_beast_me() (they saw the beast and say so), sick_knew_me() (they saw the player turn),
-- sick_knower_me() (kept, asks, paid, told, ""), sick_knower_came_me(), sick_silence_me() (their
-- price), sick_owes_me() (what the player owes this healer), sick_bitten_me().
local SICK_ASKS: { [string]: { string } } = {
	is_healer = { "is_healer", "b" },
	is_sick_reeve = { "is_sick_reeve", "b" },
	is_sick_crier = { "is_sick_crier", "b" },
	is_sick_watch = { "is_sick_watch", "b" },
	sick_saw_beast_me = { "sick_saw_beast_me", "b" },
	sick_knew_me = { "sick_knew_me", "b" },
	sick_knower_me = { "sick_knower_me", "t" },
	sick_knower_came_me = { "sick_knower_came_me", "b" },
	sick_silence_me = { "sick_silence_me", "n" },
	sick_owes_me = { "sick_owes_me", "n" },
	sick_bitten_me = { "sick_bitten_me", "b" },
}

-- Wounds before the reeve, wear at the anvil (Round 64, wounds.rs). The healer's look at the
-- player's wounds (<<wounds_look>>): wounds_hurt() (any wound or scar now), wounds_found(),
-- wounds_named() each wound in words, wounds_count(), wounds_worst_does(), wounds_bleeding(),
-- wounds_bind_price(), wounds_price(), wounds_have(), wounds_refused(), wounds_why(),
-- wounds_scars(), wounds_scar_price(), wounds_all_price(), wounds_scar_words(),
-- wounds_severed(), wounds_by() the named hand of the worst, wounds_by_first() they struck
-- first, wounds_can_complain(), wounds_complain_other(), wounds_healer(). The fray and its
-- court (the latest, or the one the court speaks of): wounds_other(), wounds_place_words(),
-- wounds_me_first(), wounds_complained_by_me(), wounds_pending(), wounds_court_day(),
-- wounds_you() how the court names the player, wounds_took_me(), wounds_took_them(),
-- wounds_sworn() the healer's oath on the one struck first, wounds_sworn_striker(),
-- wounds_danger(), wounds_harder(), wounds_mayhem(), wounds_striker(), wounds_struck(),
-- wounds_mercy(), wounds_mercy_back(), wounds_blood(), wounds_bot(), wounds_leech(),
-- wounds_days(), wounds_wage(), wounds_days_words() (", 6 for three days lost"), wounds_back() what the one struck pays back if harder,
-- wounds_to_me(), wounds_from_me(), wounds_got(), wounds_paid(), wounds_owed(), wounds_due(),
-- wounds_held(), wounds_hold_place(), wounds_pledge(), wounds_absent(), wounds_out(),
-- wounds_reeve(). The anvil (<<anvil_look>>): anvil_found(), anvil_named(), anvil_count(),
-- anvil_worst(), anvil_worst_price(), anvil_worst_broke(), anvil_total(), anvil_have(),
-- anvil_worn() (anything worn now), anvil_broke(), anvil_last(), anvil_last_price(),
-- anvil_mended_n().
local WOUNDS_GLOBAL: { [string]: { string } } = {
	wounds_hurt = { "wounds_hurt", "b" },
	wounds_found = { "wounds_found", "b" },
	wounds_named = { "wounds_named", "t" },
	wounds_count = { "wounds_count", "n" },
	wounds_worst_does = { "wounds_worst_does", "t" },
	wounds_bleeding = { "wounds_bleeding", "b" },
	wounds_bind_price = { "wounds_bind_price", "n" },
	wounds_price = { "wounds_price", "n" },
	wounds_have = { "wounds_have", "n" },
	wounds_refused = { "wounds_refused", "b" },
	wounds_why = { "wounds_why", "t" },
	wounds_scars = { "wounds_scars", "n" },
	wounds_scar_price = { "wounds_scar_price", "n" },
	wounds_all_price = { "wounds_all_price", "n" },
	wounds_scar_words = { "wounds_scar_words", "t" },
	wounds_severed = { "wounds_severed", "t" },
	wounds_by = { "wounds_by", "t" },
	wounds_by_first = { "wounds_by_first", "b" },
	wounds_can_complain = { "wounds_can_complain", "b" },
	wounds_complain_other = { "wounds_complain_other", "t" },
	wounds_healer = { "wounds_healer", "t" },
	wounds_other = { "wounds_other", "t" },
	wounds_place_words = { "wounds_place_words", "t" },
	wounds_me_first = { "wounds_me_first", "b" },
	wounds_complained_by_me = { "wounds_complained_by_me", "b" },
	wounds_pending = { "wounds_pending", "b" },
	wounds_court_day = { "wounds_court_day", "t" },
	wounds_you = { "wounds_you", "t" },
	wounds_took_me = { "wounds_took_me", "t" },
	wounds_took_them = { "wounds_took_them", "t" },
	wounds_sworn = { "wounds_sworn", "t" },
	wounds_sworn_striker = { "wounds_sworn_striker", "t" },
	wounds_danger = { "wounds_danger", "b" },
	wounds_harder = { "wounds_harder", "b" },
	wounds_mayhem = { "wounds_mayhem", "b" },
	wounds_striker = { "wounds_striker", "t" },
	wounds_struck = { "wounds_struck", "t" },
	wounds_mercy = { "wounds_mercy", "n" },
	wounds_mercy_back = { "wounds_mercy_back", "n" },
	wounds_blood = { "wounds_blood", "b" },
	wounds_bot = { "wounds_bot", "n" },
	wounds_leech = { "wounds_leech", "n" },
	wounds_days = { "wounds_days", "n" },
	wounds_wage = { "wounds_wage", "n" },
	wounds_days_words = { "wounds_days_words", "t" },
	wounds_back = { "wounds_back", "n" },
	wounds_to_me = { "wounds_to_me", "n" },
	wounds_from_me = { "wounds_from_me", "n" },
	wounds_got = { "wounds_got", "n" },
	wounds_paid = { "wounds_paid", "n" },
	wounds_owed = { "wounds_owed", "n" },
	wounds_due = { "wounds_due", "t" },
	wounds_held = { "wounds_held", "t" },
	wounds_hold_place = { "wounds_hold_place", "t" },
	wounds_pledge = { "wounds_pledge", "n" },
	wounds_absent = { "wounds_absent", "b" },
	wounds_out = { "wounds_out", "b" },
	wounds_reeve = { "wounds_reeve", "t" },
	anvil_found = { "anvil_found", "b" },
	anvil_named = { "anvil_named", "t" },
	anvil_count = { "anvil_count", "n" },
	anvil_worst = { "anvil_worst", "t" },
	anvil_worst_price = { "anvil_worst_price", "n" },
	anvil_worst_broke = { "anvil_worst_broke", "b" },
	anvil_total = { "anvil_total", "n" },
	anvil_have = { "anvil_have", "n" },
	anvil_worn = { "anvil_worn", "b" },
	anvil_broke = { "anvil_broke", "t" },
	anvil_last = { "anvil_last", "t" },
	anvil_last_price = { "anvil_last_price", "n" },
	anvil_mended_n = { "anvil_mended_n", "n" },
}

-- Of the speaker: is_smith(), is_wounds_healer(), is_wounds_reeve(), fray_with_me() (a fray
-- with wounds), fray_first_me() (they struck first), wounds_held_me().
local WOUNDS_ASKS: { [string]: { string } } = {
	is_smith = { "is_smith", "b" },
	is_wounds_healer = { "is_wounds_healer", "b" },
	is_wounds_reeve = { "is_wounds_reeve", "b" },
	fray_with_me = { "fray_with_me", "b" },
	fray_first_me = { "fray_first_me", "b" },
	wounds_held_me = { "wounds_held_me", "b" },
}

-- Armed in the market, what folk notice, the view of arms (Round 65, arms.rs). The line in hand
-- (a bark's own matter): arms_what() the arms it speaks of ("your arming sword"),
-- arms_ctx_host(); arms_you() how the court names the player, arms_reeve(), arms_watch(),
-- arms_host() last night's host; arms_armed() going armed now, arms_carried(),
-- arms_in_market(), arms_market_open(), arms_excused() ("cry", "leave" or ""); the court:
-- arms_fine(), arms_worth(), arms_second(), arms_absent(), arms_held() (the reeve keeps
-- something), arms_held_heard(), arms_held_what(), arms_held_fine(), arms_court_day(),
-- arms_host_fine(), arms_pledge(), arms_leave_fee(), arms_leave_today(), arms_have(),
-- arms_owed(), arms_redeem_days(), arms_left_any(). A notice: notice_what(), notice_smith(),
-- notice_healer(), notice_watch(). The view: view_who(), view_of(), view_arms(),
-- view_default(), view_fine(), view_still(), view_class(), view_needs(), view_defaults(),
-- view_next_day().
local ARMS_GLOBAL: { [string]: { string } } = {
	arms_what = { "arms_what", "t" },
	arms_ctx_host = { "arms_ctx_host", "t" },
	arms_you = { "arms_you", "t" },
	arms_reeve = { "arms_reeve", "t" },
	arms_watch = { "arms_watch", "t" },
	arms_host = { "arms_host", "t" },
	arms_armed = { "arms_armed", "b" },
	arms_carried = { "arms_carried", "b" },
	arms_in_market = { "arms_in_market", "b" },
	arms_market_open = { "arms_market_open", "b" },
	arms_excused = { "arms_excused", "t" },
	arms_fine = { "arms_fine", "n" },
	arms_worth = { "arms_worth", "n" },
	arms_second = { "arms_second", "b" },
	arms_absent = { "arms_absent", "b" },
	arms_held = { "arms_held", "b" },
	arms_held_heard = { "arms_held_heard", "b" },
	arms_held_what = { "arms_held_what", "t" },
	arms_held_fine = { "arms_held_fine", "n" },
	arms_court_day = { "arms_court_day", "t" },
	arms_host_fine = { "arms_host_fine", "n" },
	arms_pledge = { "arms_pledge", "n" },
	arms_leave_fee = { "arms_leave_fee", "n" },
	arms_leave_today = { "arms_leave_today", "b" },
	arms_have = { "arms_have", "n" },
	arms_owed = { "arms_owed", "n" },
	arms_redeem_days = { "arms_redeem_days", "n" },
	arms_left_any = { "arms_left_any", "b" },
	notice_what = { "notice_what", "t" },
	notice_smith = { "notice_smith", "t" },
	notice_healer = { "notice_healer", "t" },
	notice_watch = { "notice_watch", "t" },
	view_who = { "view_who", "t" },
	view_of = { "view_of", "t" },
	view_arms = { "view_arms", "t" },
	view_default = { "view_default", "t" },
	view_fine = { "view_fine", "n" },
	view_still = { "view_still", "b" },
	view_class = { "view_class", "t" },
	view_needs = { "view_needs", "t" },
	view_defaults = { "view_defaults", "n" },
	view_next_day = { "view_next_day", "t" },
}

-- Of the speaker: is_arms_reeve(), is_arms_watch(), is_arms_host() (the player slept under
-- their roof last night), is_arms_constable(), arms_left_with_me(), arms_left_words().
local ARMS_ASKS: { [string]: { string } } = {
	is_arms_reeve = { "is_arms_reeve", "b" },
	is_arms_watch = { "is_arms_watch", "b" },
	is_arms_host = { "is_arms_host", "b" },
	is_arms_constable = { "is_arms_constable", "b" },
	arms_left_with_me = { "arms_left_with_me", "b" },
	arms_left_words = { "arms_left_words", "t" },
}

-- Titles the Valley gives (Round 66, offices.rs): offices_style() what the Valley calls the
-- player ("ale-taster of the Valley", "of the Valley"), offices_office(), offices_you(),
-- offices_reeve(); the tithing: tithing_sworn(), tithing_pledge(), tithing_of(), tithing_due()
-- (received, to be sworn at the next view); the office: office_held(), office_pending() (chosen,
-- not answered), office_again(), office_terms(), office_excuse(), office_refuse(), office_with(),
-- office_have(), offices_owed(); leet_next_day(), leet_penny(). The tasting in hand:
-- ale_brewer(), ale_quality() ("good", "thin", "sour"), ale_sealed(), ale_early(), ale_bribe(),
-- ale_price() (the price set: "full", "half", "none"). A line of the view: leet_who(),
-- leet_of(), leet_you() (leet_you_cap() to begin a sentence), leet_with(), leet_instead(),
-- leet_brewer(), leet_fault(), leet_fault_kind() ("early", "measure", "thin", "sour"),
-- leet_fine(), leet_fee(), leet_still(), leet_n(); what the watch and the neighbours bring
-- (Round 67): leet_by() who presents, leet_who_cap(), offices_presents() how many wait.
local OFFICES_GLOBAL: { [string]: { string } } = {
	offices_style = { "offices_style", "t" },
	offices_office = { "offices_office", "t" },
	offices_you = { "offices_you", "t" },
	offices_reeve = { "offices_reeve", "t" },
	tithing_sworn = { "tithing_sworn", "b" },
	tithing_pledge = { "tithing_pledge", "t" },
	tithing_of = { "tithing_of", "t" },
	tithing_due = { "tithing_due", "b" },
	office_held = { "office_held", "b" },
	office_pending = { "office_pending", "b" },
	office_again = { "office_again", "b" },
	office_terms = { "office_terms", "n" },
	office_excuse = { "office_excuse", "n" },
	office_refuse = { "office_refuse", "n" },
	office_with = { "office_with", "t" },
	office_have = { "office_have", "n" },
	offices_owed = { "offices_owed", "n" },
	leet_next_day = { "leet_next_day", "t" },
	leet_penny = { "leet_penny", "n" },
	ale_brewer = { "ale_brewer", "t" },
	ale_quality = { "ale_quality", "t" },
	ale_sealed = { "ale_sealed", "b" },
	ale_early = { "ale_early", "b" },
	ale_bribe = { "ale_bribe", "b" },
	ale_price = { "ale_price", "t" },
	leet_who = { "leet_who", "t" },
	leet_of = { "leet_of", "t" },
	leet_you = { "leet_you", "t" },
	leet_you_cap = { "leet_you_cap", "t" },
	leet_with = { "leet_with", "t" },
	leet_instead = { "leet_instead", "t" },
	leet_brewer = { "leet_brewer", "t" },
	leet_fault = { "leet_fault", "t" },
	leet_fault_kind = { "leet_fault_kind", "t" },
	leet_by = { "leet_by", "t" },
	leet_who_cap = { "leet_who_cap", "t" },
	offices_presents = { "offices_presents", "n" },
	leet_fine = { "leet_fine", "n" },
	leet_fee = { "leet_fee", "n" },
	leet_still = { "leet_still", "b" },
	leet_n = { "leet_n", "n" },
}

-- Of the speaker: is_offices_reeve(), is_chief_pledge(), is_my_pledge() (the player's chief
-- pledge), is_due_pledge() (the one who'll bring them to be sworn), is_brewer(),
-- is_defiant_brewer(), is_bribing_brewer(), is_other_taster(), ale_up_me() (their ale is up and
-- untasted), ale_tasted_me().
local OFFICES_ASKS: { [string]: { string } } = {
	is_offices_reeve = { "is_offices_reeve", "b" },
	is_chief_pledge = { "is_chief_pledge", "b" },
	is_my_pledge = { "is_my_pledge", "b" },
	is_due_pledge = { "is_due_pledge", "b" },
	is_brewer = { "is_brewer", "b" },
	is_defiant_brewer = { "is_defiant_brewer", "b" },
	is_bribing_brewer = { "is_bribing_brewer", "b" },
	is_other_taster = { "is_other_taster", "b" },
	ale_up_me = { "ale_up_me", "b" },
	ale_tasted_me = { "ale_tasted_me", "b" },
}

-- After the bell (Round 67, curfew.rs): curfew_rung() (after the bell tonight), curfew_sit()
-- (chits to sit on in a tavern), curfew_have(), curfew_from() (the taverner who kept them
-- tonight, once they've left), curfew_met_tonight(), curfew_you(), curfew_you_cap(); a line in
-- hand: curfew_house(), curfew_taverner().
local CURFEW_GLOBAL: { [string]: { string } } = {
	curfew_rung = { "curfew_rung", "b" },
	curfew_sit = { "curfew_sit", "n" },
	curfew_have = { "curfew_have", "n" },
	curfew_from = { "curfew_from", "t" },
	curfew_past = { "curfew_past", "t" },
	curfew_met_tonight = { "curfew_met_tonight", "n" },
	curfew_you = { "curfew_you", "t" },
	curfew_you_cap = { "curfew_you_cap", "t" },
	curfew_house = { "curfew_house", "t" },
	curfew_taverner = { "curfew_taverner", "t" },
}

-- Of the speaker: is_taverner(), is_curfew_watch(), sitting_here() (the player sits on in
-- their tavern tonight), can_sit_here().
local CURFEW_ASKS: { [string]: { string } } = {
	is_taverner = { "is_taverner", "b" },
	is_curfew_watch = { "is_curfew_watch", "b" },
	sitting_here = { "sitting_here", "b" },
	can_sit_here = { "can_sit_here", "b" },
}

-- The lights on the barrow (Round 68, necromancer.rs): necro_who(), necro_words(),
-- necro_place() (where the digger digs), necro_signs() (how many signs the player heard),
-- necro_heard(key), necro_warrant(), necro_outcome() ("", fight, slain, taken, shared, gone),
-- necro_bag() ("", carried, keeper, laid, gone), necro_harm() (the dead killed a ewe),
-- necro_meetings(), necro_bounty(), necro_share(), necro_digging(), necro_court_when() ("at
-- noon today"), necro_court() (released, held), necro_keeper(), necro_reeve(), necro_you(),
-- necro_you_cap().
local NECRO_GLOBAL: { [string]: { string } } = {
	necro_who = { "necro_who", "t" },
	necro_words = { "necro_words", "t" },
	necro_place = { "necro_place", "t" },
	necro_signs = { "necro_signs", "n" },
	necro_heard = { "necro_heard", "b" },
	necro_warrant = { "necro_warrant", "b" },
	necro_outcome = { "necro_outcome", "t" },
	necro_bag = { "necro_bag", "t" },
	necro_harm = { "necro_harm", "b" },
	necro_meetings = { "necro_meetings", "n" },
	necro_bounty = { "necro_bounty", "n" },
	necro_share = { "necro_share", "n" },
	necro_digging = { "necro_digging", "b" },
	necro_court_when = { "necro_court_when", "t" },
	necro_court = { "necro_court", "t" },
	necro_keeper = { "necro_keeper", "t" },
	necro_reeve = { "necro_reeve", "t" },
	necro_you = { "necro_you", "t" },
	necro_you_cap = { "necro_you_cap", "t" },
}

-- Of the speaker: necro_can_tell(key) (they saw that sign and can tell it now), is_necro()
-- (the digger), is_necro_reeve(), is_necro_keeper(), necro_can_warrant(),
-- necro_can_bounty(), necro_can_lay().
local NECRO_ASKS: { [string]: { string } } = {
	necro_can_tell = { "can_tell", "b" },
	is_necro = { "is_necro", "b" },
	is_necro_reeve = { "is_necro_reeve", "b" },
	is_necro_keeper = { "is_necro_keeper", "b" },
	necro_can_warrant = { "can_warrant", "b" },
	necro_can_bounty = { "can_bounty", "b" },
	necro_can_lay = { "can_lay", "b" },
}

-- The dead who walk (Round 69, revenant.rs): rev_who(), rev_words(), rev_grave() (where the
-- dead lies, as said), rev_pyre(), rev_kin(), rev_keeper(), rev_reeve(), rev_wronged(),
-- rev_wrong() (what the dead did, as confessed), rev_signs() (signs the player heard),
-- rev_heard(key), rev_called() (names called at doors), rev_sick(), rev_name() (whose name
-- was called, in its barks), rev_wound() (struck by night), rev_confessed(), rev_righted(),
-- rev_leave() (the bold have the reeve's leave), rev_opening() ("", lay, burn),
-- rev_open_when() ("tomorrow at noon"), rev_outcome() ("", laid, burned), rev_nights(),
-- rev_walking(), rev_you(), rev_you_cap().
local REV_GLOBAL: { [string]: { string } } = {
	rev_who = { "rev_who", "t" },
	rev_words = { "rev_words", "t" },
	rev_grave = { "rev_grave", "t" },
	rev_pyre = { "rev_pyre", "t" },
	rev_kin = { "rev_kin", "t" },
	rev_keeper = { "rev_keeper", "t" },
	rev_reeve = { "rev_reeve", "t" },
	rev_wronged = { "rev_wronged", "t" },
	rev_wrong = { "rev_wrong", "t" },
	rev_signs = { "rev_signs", "n" },
	rev_heard = { "rev_heard", "b" },
	rev_called = { "rev_called", "n" },
	rev_sick = { "rev_sick", "n" },
	rev_name = { "rev_name", "t" },
	rev_wound = { "rev_wound", "b" },
	rev_confessed = { "rev_confessed", "b" },
	rev_righted = { "rev_righted", "b" },
	rev_leave = { "rev_leave", "b" },
	rev_opening = { "rev_opening", "t" },
	rev_open_when = { "rev_open_when", "t" },
	rev_outcome = { "rev_outcome", "t" },
	rev_nights = { "rev_nights", "n" },
	rev_walking = { "rev_walking", "b" },
	rev_you = { "rev_you", "t" },
	rev_you_cap = { "rev_you_cap", "t" },
}

-- Of the speaker: rev_can_tell(key) (they know that sign and can tell it now), is_rev() (the
-- dead), is_rev_kin(), is_rev_keeper(), is_rev_reeve(), rev_was_called() (the dead called
-- their name), rev_can_watch(), rev_can_leave(), rev_can_right(), rev_can_lay_day().
local REV_ASKS: { [string]: { string } } = {
	rev_can_tell = { "can_tell", "b" },
	is_rev = { "is_rev", "b" },
	is_rev_kin = { "is_rev_kin", "b" },
	is_rev_keeper = { "is_rev_keeper", "b" },
	is_rev_reeve = { "is_rev_reeve", "b" },
	rev_was_called = { "rev_was_called", "b" },
	rev_can_watch = { "can_watch", "b" },
	rev_can_leave = { "can_leave", "b" },
	rev_can_right = { "can_right", "b" },
	rev_can_lay_day = { "can_lay_day", "b" },
}

-- The constable's staff (Round 70, constable.rs): con_office() ("", chosen, serving, excused,
-- refused, done), con_serving(), con_pending(), con_you(), con_you_cap(), con_reeve(),
-- con_instead(), con_excuse(), con_refuse(), con_have(), con_wright(), con_cost(), con_penny(),
-- con_pennies(), con_houses(), con_asked(), con_refused(), con_stocks() ("", broken, paid,
-- mended, kept), con_watch_nights(), con_watch_tonight(), con_watch_left(), con_watch_first(),
-- con_hue() ("", raised, found, justly, unjustly, cold), con_hue_by(), con_hue_on(),
-- con_hue_what(), con_hue_saw(), con_hue_idle(), con_hue_rightly(), con_hue_found(),
-- con_hue_right(), con_open(kind) (a fault of that kind to present now), con_open_n(),
-- con_fault(kind), con_fault_who(kind), con_last_who(), con_last_fine(), con_who(), con_what(),
-- con_missing(), con_fine() (of the bark being said), con_presented(), con_kept(), con_known().
local CON_GLOBAL: { [string]: { string } } = {
	con_office = { "con_office", "t" },
	con_serving = { "con_serving", "b" },
	con_pending = { "con_pending", "b" },
	con_you = { "con_you", "t" },
	con_you_cap = { "con_you_cap", "t" },
	con_reeve = { "con_reeve", "t" },
	con_instead = { "con_instead", "t" },
	con_excuse = { "con_excuse", "n" },
	con_refuse = { "con_refuse", "n" },
	con_have = { "con_have", "n" },
	con_wright = { "con_wright", "t" },
	con_cost = { "con_cost", "n" },
	con_penny = { "con_penny", "n" },
	con_pennies = { "con_pennies", "n" },
	con_houses = { "con_houses", "n" },
	con_asked = { "con_asked", "n" },
	con_refused = { "con_refused", "t" },
	con_stocks = { "con_stocks", "t" },
	con_watch_nights = { "con_watch_nights", "n" },
	con_watch_tonight = { "con_watch_tonight", "t" },
	con_watch_left = { "con_watch_left", "t" },
	con_watch_first = { "con_watch_first", "t" },
	con_hue = { "con_hue", "t" },
	con_hue_by = { "con_hue_by", "t" },
	con_hue_on = { "con_hue_on", "t" },
	con_hue_what = { "con_hue_what", "t" },
	con_hue_saw = { "con_hue_saw", "t" },
	con_hue_idle = { "con_hue_idle", "t" },
	con_hue_rightly = { "con_hue_rightly", "b" },
	con_hue_found = { "con_hue_found", "b" },
	con_hue_right = { "con_hue_right", "b" },
	con_open = { "con_open", "b" },
	con_open_n = { "con_open_n", "n" },
	con_fault = { "con_fault", "t" },
	con_fault_who = { "con_fault_who", "t" },
	con_last_who = { "con_last_who", "t" },
	con_last_fine = { "con_last_fine", "n" },
	con_who = { "con_who", "t" },
	con_what = { "con_what", "t" },
	con_missing = { "con_missing", "t" },
	con_fine = { "con_fine", "n" },
	con_presented = { "con_presented", "n" },
	con_kept = { "con_kept", "n" },
	con_known = { "con_known", "n" },
}

-- Of the speaker: is_con_reeve(), is_con_wright(), is_con_defaulter(), is_con_refuser(),
-- con_on_watch() (on tonight's watch, not told yet), con_told_watch(), con_penny_due(),
-- is_hue_by(), is_hue_on(), is_hue_saw(), con_hue_open(), con_asked_me().
local CON_ASKS: { [string]: { string } } = {
	is_con_reeve = { "is_con_reeve", "b" },
	is_con_wright = { "is_con_wright", "b" },
	is_con_defaulter = { "is_con_defaulter", "b" },
	is_con_refuser = { "is_con_refuser", "b" },
	con_on_watch = { "con_on_watch", "b" },
	con_told_watch = { "con_told_watch", "b" },
	con_penny_due = { "con_penny_due", "b" },
	is_hue_by = { "is_hue_by", "b" },
	is_hue_on = { "is_hue_on", "b" },
	is_hue_saw = { "is_hue_saw", "b" },
	con_hue_open = { "con_hue_open", "b" },
	con_asked_me = { "con_asked_me", "b" },
}

-- The shrine ale (Round 71, shrine_ale.rs): sa_game_open("butts") asks "sa_game_open:butts".
local SA_GLOBAL: { [string]: { string } } = {
	sa_warden = { "sa_warden", "t" },
	sa_warden2 = { "sa_warden2", "t" },
	sa_you = { "sa_you", "t" },
	sa_asking = { "sa_asking", "b" },
	sa_open = { "sa_open", "b" },
	sa_counted = { "sa_counted", "b" },
	sa_asked_n = { "sa_asked_n", "n" },
	sa_houses_n = { "sa_houses_n", "n" },
	sa_houses_left = { "sa_houses_left", "n" },
	sa_malt = { "sa_malt", "n" },
	sa_pence = { "sa_pence", "n" },
	sa_boughs_cut = { "sa_boughs_cut", "b" },
	sa_bower = { "sa_bower", "b" },
	sa_king = { "sa_king", "t" },
	sa_king_you = { "sa_king_you", "b" },
	sa_king_named = { "sa_king_named", "b" },
	sa_instead = { "sa_instead", "t" },
	sa_box_n = { "sa_box_n", "n" },
	sa_box_short = { "sa_box_short", "n" },
	sa_box_left = { "sa_box_left", "n" },
	sa_handed = { "sa_handed", "t" },
	sa_quarts_left = { "sa_quarts_left", "n" },
	sa_price = { "sa_price", "n" },
	sa_roof_need = { "sa_roof_need", "n" },
	sa_total = { "sa_total", "n" },
	sa_roof = { "sa_roof", "t" },
	sa_mended = { "sa_mended", "b" },
	sa_spilled = { "sa_spilled", "n" },
	sa_given = { "sa_given", "n" },
	sa_who = { "sa_who", "t" },
	sa_game_open = { "sa_game_open", "b" },
	sa_result = { "sa_result", "t" },
	sa_fee = { "sa_fee", "n" },
	sa_prize = { "sa_prize", "n" },
	sa_rival = { "sa_rival", "t" },
	sa_kicking = { "sa_kicking", "t" },
	sa_constable = { "sa_constable", "b" },
	sa_young = { "sa_young", "t" },
	sa_teller = { "sa_teller", "t" },
}

local SA_ASKS: { [string]: { string } } = {
	is_sa_warden = { "is_sa_warden", "b" },
	is_sa_house = { "is_sa_house", "b" },
	sa_asked_me = { "sa_asked_me", "b" },
	sa_gives = { "sa_gives", "t" },
	is_sa_giver = { "is_sa_giver", "b" },
	sa_gave_me = { "sa_gave_me", "b" },
	sa_my_gift = { "sa_my_gift", "n" },
	is_sa_butts = { "is_sa_butts", "b" },
	is_sa_ring = { "is_sa_ring", "b" },
	is_sa_young = { "is_sa_young", "b" },
}

-- Beating the bounds (Round 72, bounds.rs).
local BD_GLOBAL: { [string]: { string } } = {
	bd_asking = { "bd_asking", "b" },
	bd_asked = { "bd_asked", "b" },
	bd_walk_day = { "bd_walk_day", "b" },
	bd_walking = { "bd_walking", "b" },
	bd_ended = { "bd_ended", "b" },
	bd_keeper = { "bd_keeper", "t" },
	bd_eldest = { "bd_eldest", "t" },
	bd_reeve = { "bd_reeve", "t" },
	bd_boy = { "bd_boy", "t" },
	bd_you = { "bd_you", "t" },
	bd_start_h = { "bd_start_h", "n" },
	bd_first = { "bd_first", "t" },
	bd_station = { "bd_station", "t" },
	bd_bumped = { "bd_bumped", "t" },
	bd_stone = { "bd_stone", "t" },
	bd_confessed = { "bd_confessed", "b" },
	bd_stone_by = { "bd_stone_by", "t" },
	bd_wronged = { "bd_wronged", "t" },
	bd_feet = { "bd_feet", "n" },
	bd_hedge = { "bd_hedge", "t" },
	bd_hedger = { "bd_hedger", "t" },
	bd_ford = { "bd_ford", "t" },
	bd_constable = { "bd_constable", "b" },
	bd_neighbour = { "bd_neighbour", "t" },
	bd_their_keeper = { "bd_their_keeper", "t" },
	bd_strip = { "bd_strip", "t" },
	bd_kept_n = { "bd_kept_n", "n" },
	bd_stations_n = { "bd_stations_n", "n" },
	bd_walked = { "bd_walked", "b" },
	bd_pay = { "bd_pay", "n" },
}

local BD_ASKS: { [string]: { string } } = {
	is_bd_keeper = { "is_bd_keeper", "b" },
	is_bd_eldest = { "is_bd_eldest", "b" },
	is_bd_hedger = { "is_bd_hedger", "b" },
	is_bd_neighbour = { "is_bd_neighbour", "b" },
	is_bd_walker = { "is_bd_walker", "b" },
}

-- The harvest (Round 73, harvest.rs).
local HV_GLOBAL: { [string]: { string } } = {
	hv_asking = { "hv_asking", "b" },
	hv_asked = { "hv_asked", "b" },
	hv_boon_day = { "hv_boon_day", "b" },
	hv_reaping = { "hv_reaping", "b" },
	hv_ended = { "hv_ended", "b" },
	hv_reeve = { "hv_reeve", "t" },
	hv_hayward = { "hv_hayward", "t" },
	hv_keeper = { "hv_keeper", "t" },
	hv_sexton = { "hv_sexton", "t" },
	hv_baker = { "hv_baker", "t" },
	hv_eldest = { "hv_eldest", "t" },
	hv_spokesman = { "hv_spokesman", "t" },
	hv_acre = { "hv_acre", "t" },
	hv_field = { "hv_field", "t" },
	hv_you = { "hv_you", "t" },
	hv_horn_h = { "hv_horn_h", "n" },
	hv_glean_h = { "hv_glean_h", "n" },
	hv_station = { "hv_station", "t" },
	hv_cut = { "hv_cut", "n" },
	hv_custom = { "hv_custom", "n" },
	hv_per = { "hv_per", "n" },
	hv_baked = { "hv_baked", "n" },
	hv_keeper_here = { "hv_keeper_here", "b" },
	hv_meal = { "hv_meal", "t" },
	hv_tither = { "hv_tither", "t" },
	hv_hidden = { "hv_hidden", "n" },
	hv_owes_you = { "hv_owes_you", "b" },
	hv_constable = { "hv_constable", "b" },
	hv_tithe = { "hv_tithe", "t" },
	hv_neck = { "hv_neck", "t" },
	hv_reaped = { "hv_reaped", "b" },
	hv_glean = { "hv_glean", "t" },
	hv_poor = { "hv_poor", "t" },
	hv_able = { "hv_able", "t" },
	hv_fine = { "hv_fine", "n" },
	hv_kept_n = { "hv_kept_n", "n" },
}

local HV_ASKS: { [string]: { string } } = {
	is_hv_reeve = { "is_hv_reeve", "b" },
	is_hv_hayward = { "is_hv_hayward", "b" },
	is_hv_reaper = { "is_hv_reaper", "b" },
	is_hv_gleaner = { "is_hv_gleaner", "b" },
	is_hv_tither = { "is_hv_tither", "b" },
}

-- Michaelmas (Round 74, michaelmas.rs).
local MC_GLOBAL: { [string]: { string } } = {
	mc_asking = { "mc_asking", "b" },
	mc_asked = { "mc_asked", "b" },
	mc_court_day = { "mc_court_day", "b" },
	mc_ended = { "mc_ended", "b" },
	mc_auditor = { "mc_auditor", "t" },
	mc_old_reeve = { "mc_old_reeve", "t" },
	mc_hayward = { "mc_hayward", "t" },
	mc_keeper = { "mc_keeper", "t" },
	mc_foreman = { "mc_foreman", "t" },
	mc_constable = { "mc_constable", "t" },
	mc_you = { "mc_you", "t" },
	mc_court_h = { "mc_court_h", "n" },
	mc_fair_h = { "mc_fair_h", "n" },
	mc_charged = { "mc_charged", "n" },
	mc_foil = { "mc_foil", "n" },
	mc_short = { "mc_short", "n" },
	mc_honest = { "mc_honest", "b" },
	mc_ate_short = { "mc_ate_short", "b" },
	mc_saw_tithe = { "mc_saw_tithe", "b" },
	mc_account = { "mc_account", "t" },
	mc_named = { "mc_named", "t" },
	mc_reeve = { "mc_reeve", "t" },
	mc_richest = { "mc_richest", "t" },
	mc_holder = { "mc_holder", "t" },
	mc_poor = { "mc_poor", "t" },
	mc_is_constable = { "mc_is_constable", "b" },
	mc_constable_here = { "mc_constable_here", "b" },
	mc_lurer = { "mc_lurer", "t" },
	mc_carter = { "mc_carter", "t" },
	mc_master = { "mc_master", "t" },
	mc_offer = { "mc_offer", "n" },
	mc_statute = { "mc_statute", "n" },
	mc_lure = { "mc_lure", "t" },
	mc_seeker = { "mc_seeker", "t" },
	mc_hires_seeker = { "mc_hires_seeker", "t" },
	mc_sent_off = { "mc_sent_off", "b" },
	mc_ash = { "mc_ash", "t" },
	mc_fasten = { "mc_fasten", "n" },
	mc_kept_n = { "mc_kept_n", "n" },
}

local MC_ASKS: { [string]: { string } } = {
	is_mc_reeve = { "is_mc_reeve", "b" },
	is_mc_hayward = { "is_mc_hayward", "b" },
	is_mc_servant = { "is_mc_servant", "b" },
	is_mc_seeker = { "is_mc_seeker", "b" },
	is_mc_homage = { "is_mc_homage", "b" },
	mc_token = { "mc_token", "t" },
}

-- Martinmas (Round 75, martinmas.rs).
local MT_GLOBAL: { [string]: { string } } = {
	mt_asking = { "mt_asking", "b" },
	mt_asked = { "mt_asked", "b" },
	mt_pannage_day = { "mt_pannage_day", "b" },
	mt_martinmas = { "mt_martinmas", "b" },
	mt_season = { "mt_season", "b" },
	mt_ended = { "mt_ended", "b" },
	mt_reeve = { "mt_reeve", "t" },
	mt_hayward = { "mt_hayward", "t" },
	mt_keeper = { "mt_keeper", "t" },
	mt_swineherd = { "mt_swineherd", "t" },
	mt_foreman = { "mt_foreman", "t" },
	mt_poor = { "mt_poor", "t" },
	mt_gate_h = { "mt_gate_h", "n" },
	mt_rent_h = { "mt_rent_h", "n" },
	mt_mart_h = { "mt_mart_h", "n" },
	mt_penny = { "mt_penny", "n" },
	mt_pigs = { "mt_pigs", "n" },
	mt_short_house = { "mt_short_house", "t" },
	mt_short_drove = { "mt_short_drove", "n" },
	mt_short_says = { "mt_short_says", "n" },
	mt_unringed_house = { "mt_unringed_house", "t" },
	mt_unringed_n = { "mt_unringed_n", "n" },
	mt_ring_cost = { "mt_ring_cost", "n" },
	mt_pound_loose = { "mt_pound_loose", "n" },
	mt_stock = { "mt_stock", "n" },
	mt_foil = { "mt_foil", "n" },
	mt_count = { "mt_count", "t" },
	mt_rings = { "mt_rings", "t" },
	mt_debtor = { "mt_debtor", "t" },
	mt_debtor_poor = { "mt_debtor_poor", "b" },
	mt_owed = { "mt_owed", "n" },
	mt_rent = { "mt_rent", "t" },
	mt_hard_reeve = { "mt_hard_reeve", "b" },
	mt_distrained = { "mt_distrained", "b" },
	mt_taken = { "mt_taken", "t" },
	mt_share = { "mt_share", "t" },
	mt_kept_n = { "mt_kept_n", "n" },
}

local MT_ASKS: { [string]: { string } } = {
	is_mt_reeve = { "is_mt_reeve", "b" },
	is_mt_hayward = { "is_mt_hayward", "b" },
	is_mt_swineherd = { "is_mt_swineherd", "b" },
	is_mt_keeper = { "is_mt_keeper", "b" },
	is_mt_foreman = { "is_mt_foreman", "b" },
	is_mt_poor = { "is_mt_poor", "b" },
	mt_pigs_of = { "mt_pigs_of", "n" },
}

local CH_GLOBAL: { [string]: { string } } = {
	ch_asking = { "ch_asking", "b" },
	ch_asked = { "ch_asked", "b" },
	ch_eve = { "ch_eve", "b" },
	ch_christmas = { "ch_christmas", "b" },
	ch_twelve = { "ch_twelve", "b" },
	ch_season = { "ch_season", "b" },
	ch_ended = { "ch_ended", "b" },
	ch_reeve = { "ch_reeve", "t" },
	ch_hayward = { "ch_hayward", "t" },
	ch_keeper = { "ch_keeper", "t" },
	ch_foreman = { "ch_foreman", "t" },
	ch_poor = { "ch_poor", "t" },
	ch_yule_h = { "ch_yule_h", "n" },
	ch_hens_h = { "ch_hens_h", "n" },
	ch_dinner_h = { "ch_dinner_h", "n" },
	ch_plough_h = { "ch_plough_h", "n" },
	ch_houses = { "ch_houses", "n" },
	ch_hens = { "ch_hens", "n" },
	ch_pennies = { "ch_pennies", "n" },
	ch_pennies_for = { "ch_pennies_for", "t" },
	ch_penny_house = { "ch_penny_house", "t" },
	ch_yule = { "ch_yule", "t" },
	ch_fire = { "ch_fire", "t" },
	ch_faggot = { "ch_faggot", "b" },
	ch_debtor = { "ch_debtor", "t" },
	ch_debtor_poor = { "ch_debtor_poor", "b" },
	ch_owed = { "ch_owed", "n" },
	ch_due = { "ch_due", "t" },
	ch_pot_taken = { "ch_pot_taken", "b" },
	ch_cloth = { "ch_cloth", "t" },
	ch_candle = { "ch_candle", "n" },
	ch_hard_reeve = { "ch_hard_reeve", "b" },
	ch_kept_n = { "ch_kept_n", "n" },
}

local CH_ASKS: { [string]: { string } } = {
	is_ch_reeve = { "is_ch_reeve", "b" },
	is_ch_hayward = { "is_ch_hayward", "b" },
	is_ch_keeper = { "is_ch_keeper", "b" },
	is_ch_foreman = { "is_ch_foreman", "b" },
	is_ch_poor = { "is_ch_poor", "b" },
	is_ch_team = { "is_ch_team", "b" },
	ch_hen_of = { "ch_hen_of", "b" },
}

local CM_GLOBAL: { [string]: { string } } = {
	cm_asking = { "cm_asking", "b" },
	cm_asked = { "cm_asked", "b" },
	cm_day = { "cm_day", "b" },
	cm_season = { "cm_season", "b" },
	cm_ended = { "cm_ended", "b" },
	cm_reeve = { "cm_reeve", "t" },
	cm_hayward = { "cm_hayward", "t" },
	cm_keeper = { "cm_keeper", "t" },
	cm_shepherd = { "cm_shepherd", "t" },
	cm_poor = { "cm_poor", "t" },
	cm_horse_owner = { "cm_horse_owner", "t" },
	cm_gap_house = { "cm_gap_house", "t" },
	cm_candles_h = { "cm_candles_h", "n" },
	cm_mead_h = { "cm_mead_h", "n" },
	cm_gap_h = { "cm_gap_h", "n" },
	cm_fold_h = { "cm_fold_h", "n" },
	cm_ewes = { "cm_ewes", "n" },
	cm_ewes_left = { "cm_ewes_left", "n" },
	cm_lambs = { "cm_lambs", "n" },
	cm_truss = { "cm_truss", "n" },
	cm_pound = { "cm_pound", "n" },
	cm_unlit = { "cm_unlit", "t" },
	cm_plough_light = { "cm_plough_light", "b" },
	cm_horse = { "cm_horse", "t" },
	cm_ewe = { "cm_ewe", "t" },
	cm_gap = { "cm_gap", "t" },
	cm_mead = { "cm_mead", "t" },
	cm_fold = { "cm_fold", "t" },
	cm_fostered = { "cm_fostered", "b" },
	cm_at_fold = { "cm_at_fold", "b" },
	cm_count = { "cm_count", "t" },
	cm_hired = { "cm_hired", "b" },
	cm_hard_reeve = { "cm_hard_reeve", "b" },
	cm_kept_n = { "cm_kept_n", "n" },
}

local CM_ASKS: { [string]: { string } } = {
	is_cm_reeve = { "is_cm_reeve", "b" },
	is_cm_hayward = { "is_cm_hayward", "b" },
	is_cm_keeper = { "is_cm_keeper", "b" },
	is_cm_shepherd = { "is_cm_shepherd", "b" },
	is_cm_poor = { "is_cm_poor", "b" },
	is_cm_horse_owner = { "is_cm_horse_owner", "b" },
}

local LD_GLOBAL: { [string]: { string } } = {
	ld_asking = { "ld_asking", "b" },
	ld_asked = { "ld_asked", "b" },
	ld_day = { "ld_day", "b" },
	ld_season = { "ld_season", "b" },
	ld_easter = { "ld_easter", "b" },
	ld_ended = { "ld_ended", "b" },
	ld_reeve = { "ld_reeve", "t" },
	ld_hayward = { "ld_hayward", "t" },
	ld_horse_owner = { "ld_horse_owner", "t" },
	ld_stable = { "ld_stable", "t" },
	ld_poor = { "ld_poor", "t" },
	ld_crow_keeper = { "ld_crow_keeper", "t" },
	ld_short_house = { "ld_short_house", "t" },
	ld_penny_house = { "ld_penny_house", "t" },
	ld_amerced = { "ld_amerced", "t" },
	ld_sow_h = { "ld_sow_h", "n" },
	ld_harrow_h = { "ld_harrow_h", "n" },
	ld_crows_h = { "ld_crows_h", "n" },
	ld_eggs_h = { "ld_eggs_h", "n" },
	ld_hire = { "ld_hire", "n" },
	ld_seed_price = { "ld_seed_price", "n" },
	ld_wage = { "ld_wage", "n" },
	ld_eggs_due = { "ld_eggs_due", "n" },
	ld_eggs_have = { "ld_eggs_have", "n" },
	ld_egg_price = { "ld_egg_price", "n" },
	ld_grudge = { "ld_grudge", "b" },
	ld_seed = { "ld_seed", "t" },
	ld_harrow = { "ld_harrow", "t" },
	ld_bare = { "ld_bare", "b" },
	ld_crows = { "ld_crows", "t" },
	ld_field = { "ld_field", "t" },
	ld_eggs = { "ld_eggs", "t" },
	ld_eggs_kept = { "ld_eggs_kept", "b" },
	ld_hard_reeve = { "ld_hard_reeve", "b" },
	ld_kept_n = { "ld_kept_n", "n" },
}

local LD_ASKS: { [string]: { string } } = {
	is_ld_reeve = { "is_ld_reeve", "b" },
	is_ld_hayward = { "is_ld_hayward", "b" },
	is_ld_horse_owner = { "is_ld_horse_owner", "b" },
	is_ld_poor = { "is_ld_poor", "b" },
	is_ld_crow_keeper = { "is_ld_crow_keeper", "b" },
	is_ld_short_house = { "is_ld_short_house", "b" },
}

local function guild_value(v: any, kind: string): any
	if kind == "t" then
		return text_of(v)
	elseif kind == "n" then
		return tonumber(v) or 0
	end
	return v == true
end

function Ops:call(name: string, ...: any): any
	if name == "standing_at" then
		-- Where the conversation's chooser (the player) stands: `<<if standing_at("ear")>>`.
		local opts = rawget(self, "opts")
		return standing_at(opts and opts.chooser, text_of((...)))
	elseif name == "passed" then
		-- Whether the conversation's last skill check passed.
		return rawget(self, "passed") == true
	elseif name == "moment" then
		-- In a bark: what happened ("near", "out" or "hurry"; "" outside a walk-to choice).
		local opts = rawget(self, "opts")
		return opts and opts.moment or ""
	elseif name == "speaker" then
		-- Whose conversation it is (its owner's name; the last speaker's without one).
		local o = rawget(self, "owner")
		if o ~= nil then
			return o.name
		end
		local l = rawget(self, "last")
		return l and l.speaker or ""
	elseif name == "speaker_is_watch" then
		-- Whether the speaker keeps the watch (a guard or watchman: NPC AI's groups, or a
		-- "watch" / "guard" talk tag).
		local o = rawget(self, "owner")
		return o ~= nil and story_info("law", o, "watch") == true
	elseif name == "regard" or name == "regard_word" or name == "fears_me" then
		-- What the speaker thinks of the player (Round 48, standing.rs; the game's reputation
		-- rules write it): regard() -2 hated, -1 distrusted, 0 unknown, 1 known, 2 respected,
		-- 3 honoured, 4 revered; regard_word() its name; fears_me() whether they know the
		-- player killed someone.
		local o = rawget(self, "owner")
		local what = if name == "regard" then "tier" elseif name == "regard_word" then "word" else "fears"
		local v = if o ~= nil then story_info("regard", o, what) else nil
		if name == "regard" then
			return tonumber(v) or 0
		elseif name == "regard_word" then
			return if v == nil then "Unknown" else text_of(v)
		end
		return v == true
	elseif name == "regard_of" then
		-- What someone else (by name) thinks of the player: regard_of("Maud").
		return tonumber(story_info("regard", text_of((...)), "tier")) or 0
	elseif DISGUISE_ASKS[name] ~= nil then
		-- Disguises (Round 51), of the speaker: sees_through() whether they saw through what
		-- the player wears, one_of_us() whether they take the player for one of their own (they
		-- wear what it imitates: the watch a watch coat), talked_past() whether a lie talked
		-- them past it, suspects_me() whether they asked "Do I know you?" and weren't answered.
		local o = rawget(self, "owner")
		return o ~= nil and story_info("disguise", o, DISGUISE_ASKS[name]) == true
	elseif CASE_ASKS[name] ~= nil then
		-- Cases (Round 52), of the speaker: case_witness() whether they saw something of the
		-- open case, case_names() whom they name, case_saw() what they say they saw,
		-- case_from() / case_from_m() where they stood and how far off, case_lux() the light,
		-- case_at_hour() when, case_broken() how much of the Rule of 15 their account breaks
		-- (too far, too dark: 0 to 2), case_face_seen() whether they could have known a face,
		-- case_grudge() why they'd name whom they name, case_was_asked() whether the player
		-- asked them, case_withdrawn() whether they took it back, case_afraid() whether fear
		-- keeps them from the watch; case_kin_held() whether one of their household is held,
		-- case_is_held() whether they are; case_caught_out() whether a clue found points at
		-- them (and they haven't owned up), case_owned_up() whether they have.
		local o = rawget(self, "owner")
		local what = CASE_ASKS[name]
		local v = if o ~= nil then story_info("case", o, what) else nil
		if CASE_TEXT[what] then
			return text_of(v)
		elseif CASE_NUMBER[what] then
			return tonumber(v) or 0
		end
		return v == true
	elseif COMPANION_ASKS[name] ~= nil then
		-- Companions' talk (Round 54, companion.rs: the RPG's party), of the speaker. Hiring:
		-- hireable() whether they'd travel with the player at all, hire_kind() "follower" (for a
		-- wage) or "companion", hire_wage() chits a day, hire_can() whether they can come now,
		-- hire_cause() why not ("with_you", "room": the player leads as many as they can,
		-- "chits": too little money). With the party: in_my_party(), approval() -100..100,
		-- approval_tier() Wary, Neutral, Friendly, Loyal, Devoted; wage_days_paid() days left
		-- paid, wage_owed() whether their wage is due. Said over their head: companion_deed()
		-- the deed ("theft"), companion_deed_words() ("a lock picked"), companion_delta() how
		-- much approval moved, companion_why() why they part (dismissed, unpaid, left),
		-- companion_wage_due() the wage that fell due.
		local o = rawget(self, "owner")
		local what = COMPANION_ASKS[name]
		local v = if o ~= nil then story_info("companion", o, what) else nil
		if COMPANION_TEXT[what] then
			return text_of(v)
		elseif COMPANION_NUMBER[what] then
			return tonumber(v) or 0
		end
		return v == true
	elseif ROAD_ASKS[name] ~= nil then
		-- On the road (Round 55, road.rs: the RPG's travel), of the speaker. The way:
		-- way_name() the waystation the player would ask them of (the first in road order not
		-- found; "" none), way_knows() whether they know it, way_words() how they tell it,
		-- way_who() who would know if they don't, way_coin() what they want for it (strangers).
		-- Their cart: cart_master() whether they keep one, cart_to() / cart_from() / cart_fee()
		-- / cart_leaves() its next departure, cart_booked() whether the player has passage on
		-- it. Their letter of conduct: letter_sells(), letter_name(), letter_fee(),
		-- letter_days(); letter_owed() whether a claim on the player's letter is theirs to pay,
		-- letter_owed_chits() how much. The robbers' friend: asks_bound() whether they ask
		-- where the player is bound, told_bound() where the player told them ("" nowhere);
		-- band_sold() whether they are of a band that was waiting on a road sold (and can name
		-- who sold it), band_road() that road; sold_me_out() whether they are the one named for
		-- it (not answered yet), informer_loss() what the player lost, informer_named_by() who
		-- named them.
		local o = rawget(self, "owner")
		local what = ROAD_ASKS[name]
		local v = if o ~= nil then story_info("road", o, what) else nil
		if ROAD_TEXT[what] then
			return text_of(v)
		elseif ROAD_NUMBER[what] then
			return tonumber(v) or 0
		end
		return v == true
	elseif GUILD_GLOBAL[name] ~= nil then
		local row = GUILD_GLOBAL[name]
		return guild_value(story_info("guild", nil, row[1]), row[2])
	elseif GUILD_ASKS[name] ~= nil then
		local row = GUILD_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("guild", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif CHASE_GLOBAL[name] ~= nil then
		local row = CHASE_GLOBAL[name]
		return guild_value(story_info("chase", nil, row[1]), row[2])
	elseif CHASE_ASKS[name] ~= nil then
		local row = CHASE_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("chase", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif STRANGER_GLOBAL[name] ~= nil then
		local row = STRANGER_GLOBAL[name]
		return guild_value(story_info("stranger", nil, row[1]), row[2])
	elseif STRANGER_ASKS[name] ~= nil then
		local row = STRANGER_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("stranger", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif WARRANT_GLOBAL[name] ~= nil then
		local row = WARRANT_GLOBAL[name]
		return guild_value(story_info("warrant", nil, row[1]), row[2])
	elseif WARRANT_ASKS[name] ~= nil then
		local row = WARRANT_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("warrant", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif FISH_GLOBAL[name] ~= nil then
		local row = FISH_GLOBAL[name]
		return guild_value(story_info("fish", nil, row[1]), row[2])
	elseif FISH_ASKS[name] ~= nil then
		local row = FISH_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("fish", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif BONES_GLOBAL[name] ~= nil then
		local row = BONES_GLOBAL[name]
		return guild_value(story_info("bones", nil, row[1]), row[2])
	elseif BONES_ASKS[name] ~= nil then
		local row = BONES_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("bones", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif SICK_GLOBAL[name] ~= nil then
		local row = SICK_GLOBAL[name]
		return guild_value(story_info("sick", nil, row[1]), row[2])
	elseif SICK_ASKS[name] ~= nil then
		local row = SICK_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("sick", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif WOUNDS_GLOBAL[name] ~= nil then
		local row = WOUNDS_GLOBAL[name]
		return guild_value(story_info("wounds", nil, row[1]), row[2])
	elseif WOUNDS_ASKS[name] ~= nil then
		local row = WOUNDS_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("wounds", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif ARMS_GLOBAL[name] ~= nil then
		local row = ARMS_GLOBAL[name]
		return guild_value(story_info("arms", nil, row[1]), row[2])
	elseif ARMS_ASKS[name] ~= nil then
		local row = ARMS_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("arms", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif OFFICES_GLOBAL[name] ~= nil then
		local row = OFFICES_GLOBAL[name]
		return guild_value(story_info("offices", nil, row[1]), row[2])
	elseif OFFICES_ASKS[name] ~= nil then
		local row = OFFICES_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("offices", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif CURFEW_GLOBAL[name] ~= nil then
		local row = CURFEW_GLOBAL[name]
		return guild_value(story_info("curfew", nil, row[1]), row[2])
	elseif CURFEW_ASKS[name] ~= nil then
		local row = CURFEW_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("curfew", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif NECRO_GLOBAL[name] ~= nil then
		-- An argument rides after a colon: necro_heard("grave") asks "necro_heard:grave".
		local row = NECRO_GLOBAL[name]
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		return guild_value(story_info("necromancer", nil, what), row[2])
	elseif NECRO_ASKS[name] ~= nil then
		local row = NECRO_ASKS[name]
		local o = rawget(self, "owner")
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		local v = if o ~= nil then story_info("necromancer", o, what) else nil
		return guild_value(v, row[2])
	elseif REV_GLOBAL[name] ~= nil then
		-- An argument rides after a colon: rev_heard("bed") asks "rev_heard:bed".
		local row = REV_GLOBAL[name]
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		return guild_value(story_info("revenant", nil, what), row[2])
	elseif REV_ASKS[name] ~= nil then
		local row = REV_ASKS[name]
		local o = rawget(self, "owner")
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		local v = if o ~= nil then story_info("revenant", o, what) else nil
		return guild_value(v, row[2])
	elseif CON_GLOBAL[name] ~= nil then
		-- An argument rides after a colon: con_open("watch") asks "con_open:watch".
		local row = CON_GLOBAL[name]
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		return guild_value(story_info("constable", nil, what), row[2])
	elseif CON_ASKS[name] ~= nil then
		local row = CON_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("constable", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif SA_GLOBAL[name] ~= nil then
		local row = SA_GLOBAL[name]
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		return guild_value(story_info("shrine_ale", nil, what), row[2])
	elseif SA_ASKS[name] ~= nil then
		local row = SA_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("shrine_ale", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif BD_GLOBAL[name] ~= nil then
		local row = BD_GLOBAL[name]
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		return guild_value(story_info("bounds", nil, what), row[2])
	elseif BD_ASKS[name] ~= nil then
		local row = BD_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("bounds", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif HV_GLOBAL[name] ~= nil then
		local row = HV_GLOBAL[name]
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		return guild_value(story_info("harvest", nil, what), row[2])
	elseif HV_ASKS[name] ~= nil then
		local row = HV_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("harvest", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif MC_GLOBAL[name] ~= nil then
		local row = MC_GLOBAL[name]
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		return guild_value(story_info("michaelmas", nil, what), row[2])
	elseif MC_ASKS[name] ~= nil then
		local row = MC_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("michaelmas", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif MT_GLOBAL[name] ~= nil then
		local row = MT_GLOBAL[name]
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		return guild_value(story_info("martinmas", nil, what), row[2])
	elseif MT_ASKS[name] ~= nil then
		local row = MT_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("martinmas", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif CH_GLOBAL[name] ~= nil then
		local row = CH_GLOBAL[name]
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		return guild_value(story_info("christmas", nil, what), row[2])
	elseif CH_ASKS[name] ~= nil then
		local row = CH_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("christmas", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif CM_GLOBAL[name] ~= nil then
		local row = CM_GLOBAL[name]
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		return guild_value(story_info("candlemas", nil, what), row[2])
	elseif CM_ASKS[name] ~= nil then
		local row = CM_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("candlemas", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif LD_GLOBAL[name] ~= nil then
		local row = LD_GLOBAL[name]
		local arg = (...)
		local what = if arg ~= nil then row[1] .. ":" .. text_of(arg) else row[1]
		return guild_value(story_info("lady_day", nil, what), row[2])
	elseif LD_ASKS[name] ~= nil then
		local row = LD_ASKS[name]
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("lady_day", o, row[1]) else nil
		return guild_value(v, row[2])
	elseif FAIR_ASKS[name] ~= nil then
		-- Market day (Round 56, fair.rs), of the speaker: is_steward() whether they keep a
		-- market (the court sits before them), pleaded_against() whether a plea against them
		-- waits for the court, can_agree() whether they can still agree with the player (the
		-- plea not sat, or a short purchase not pleaded), sold_short() whether what they sold
		-- the player weighed short (not pleaded yet), forestalled_seen() whether the player saw
		-- them forestall; bargain_saved() / bargains() what and how often the player beat them
		-- down lately; shop_shut() whether their shop is shut now, shop_opens() when it opens
		-- ("seven o'clock in the morning"); market_barred(), in_pillory(), market_faults().
		local o = rawget(self, "owner")
		local what = FAIR_ASKS[name]
		local v = if o ~= nil then story_info("fair", o, what) else nil
		if FAIR_TEXT[what] then
			return text_of(v)
		elseif FAIR_NUMBER[what] then
			return tonumber(v) or 0
		end
		return v == true
	elseif PURGE_ASKS[name] ~= nil then
		-- Clearing a name (Round 54), of the speaker: purge_accused() whether they are the one
		-- to swear, purge_asked() whether the player asked them to swear with them,
		-- purge_will() whether they will, purge_why() why or why not (known, kin, spite,
		-- accuser, judge, believes, ill_fame, stranger, dead), purge_grudge() their grudge in
		-- their words, purge_ask_again() whether they refused for believing the word and have
		-- since been set right.
		local o = rawget(self, "owner")
		local what = PURGE_ASKS[name]
		local v = if o ~= nil then story_info("purge", o, what) else nil
		if what == "why" or what == "grudge" then
			return text_of(v)
		end
		return v == true
	elseif RUMOUR_ASKS[name] ~= nil then
		-- Words going round (Round 53), of the speaker's word (the one they'd tell the player,
		-- or the one this talk is about): rumour_heard() whether they have one to tell,
		-- rumour_about_me() whether it is of the player, rumour_says() what they say ("Corwen
		-- sold five pots of tin ..."), rumour_phrase() the same without whom it is of,
		-- rumour_subject() whom, rumour_title() the word's title; rumour_via() who told them
		-- ("" nobody in particular), rumour_from_talk() whether they can't say who,
		-- rumour_from_me() whether the player told them, rumour_is_source() whether they had
		-- it from nobody (saw it, or started it), rumour_spite() why they'd say it of whom
		-- they say it of ("" no grudge), rumour_hops() how many tellings from the source,
		-- rumour_set_right() whether they know it isn't so, rumour_kin() whether they won't
		-- have it said of their own, rumour_was_asked() whether the player asked who told
		-- them, rumour_is_fame() whether it is common fame, rumour_spite_behind() a teller
		-- behind them the player knows spoke from spite; rumour_gossip() what they last said
		-- aloud; rumour_news() what the player heard that they haven't.
		local o = rawget(self, "owner")
		local what = RUMOUR_ASKS[name]
		local v = if o ~= nil then story_info("rumour", o, what) else nil
		if RUMOUR_TEXT[what] then
			return text_of(v)
		elseif what == "hops" then
			return tonumber(v) or 0
		end
		return v == true
	elseif FENCE_ASKS[name] ~= nil then
		-- The fence (Round 46), of the speaker: fence_known() whether she knows them as one of
		-- the trade, fence_trusted() whether she takes hot goods too, fence_wary() whether a
		-- failed approach still has her wary; hot_goods() the stolen goods hot in her region
		-- ("" none) and hot_days() how long till word of them fades; returnable() what they
		-- carry that was stolen from the speaker and return_reward() a quarter of its worth.
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("law", o, FENCE_ASKS[name]) else nil
		if name == "hot_goods" or name == "returnable" then
			return text_of(v)
		elseif name == "hot_days" or name == "return_reward" then
			return tonumber(v) or 0
		end
		return v == true
	elseif DEAD_ASKS[name] ~= nil then
		-- The town's dead (Round 47), of the speaker: mourning() whether they mourn one of
		-- their household now and mourned() whom, killed_their_kin() whether the player killed
		-- one of them; slain() the one of theirs the player is charged with killing (the
		-- watchman at a stop: the one the stop is for), wergild() what is owed for it and
		-- can_pay_wergild() whether the player has it; buried() who the priest buries.
		local o = rawget(self, "owner")
		local v = story_info("law", o, DEAD_ASKS[name])
		if name == "slain" or name == "mourned" or name == "buried" then
			return text_of(v)
		elseif name == "wergild" then
			return tonumber(v) or 0
		end
		return v == true
	elseif ROBBED_ASKS[name] ~= nil then
		-- Robbed on the road (Round 49), of the speaker: robbed_me() whether they robbed the
		-- player (and it isn't settled), took_from_me() what of, buy_back_price() what they'd
		-- sell the thing back for (its worth) and can_buy_back() whether the player has it.
		local o = rawget(self, "owner")
		local v = if o ~= nil then story_info("law", o, ROBBED_ASKS[name]) else nil
		if name == "took_from_me" then
			return text_of(v)
		elseif name == "buy_back_price" then
			return tonumber(v) or 0
		end
		return v == true
	elseif name == "beaten_by" then
		-- How many times the speaker (or someone, by name) has put the player down: the RPG's
		-- fact beaten_by_<their name>.
		local who = (...)
		local n = if who ~= nil then text_of(who) else (rawget(self, "owner") and rawget(self, "owner").name or "")
		if n == "" then
			return 0
		end
		return tonumber(F[`beaten_by_{name_slug(n)}`]) or 0
	elseif name == "speaker_is" then
		local o = rawget(self, "owner")
		local n = if o then o.name else ""
		local want = text_of((...))
		return n == want or (string.sub(want, -1) == "*" and string.sub(n, 1, #want - 1) == string.sub(want, 1, -2))
	elseif name == "speaker_has" or name == "speaker_field" or name == "speaker_tag" then
		-- The owner's registered components: speaker_has("Merchant"), speaker_field
		-- ("Trainer.rank"), and its Talk tags: speaker_tag("innkeeper").
		local o = rawget(self, "owner")
		if o == nil then
			return if name == "speaker_field" then nil else false
		end
		local what = if name == "speaker_has" then "has" elseif name == "speaker_tag" then "tag" else "field"
		return story_info(what, o, text_of((...)))
	elseif name == "ok" then
		-- Whether the last service (<<trade>>, <<pay>>, <<rent_room>>...) worked.
		return rawget(self, "service_ok") == true
	elseif name == "why" then
		-- What stopped the last service ("" when it worked).
		local w = rawget(self, "service_why")
		return if rawget(self, "service_ok") == true or w == nil then "" else text_of(w)
	elseif name == "seconds_left" then
		-- Of the walk-to choice open now (a large number without a time limit).
		local opts = rawget(self, "opts")
		local id = rawget(self, "spots") or (opts and opts.choice)
		return (id and spots_left(id)) or 1e9
	end
	local f = Funcs[name] or D.functions[name]
	if f == nil then
		fail(`there is no function {name}() (Yarn's own, or one in dialogue.functions)`)
	end
	return f(...)
end

function Ops:has_once(key: string): boolean
	return once_seen(key, false)
end

-- True the first time (and remembers it): `<<once>>`, `<<if $x>> <<once>>` lines.
function Ops:once(key: string): boolean
	if once_seen(key, false) then
		return false
	end
	once_seen(key, true)
	return true
end

-- -------------------------------------------------------------------------- checks

-- The chance that `dice` ("2d6" or "d20") plus `mod` reaches `target`, with the automatic
-- pass and fail at the top and bottom (story.rs's check_chance).
local function chance_of(dice: string, mod: number, target: number): number
	local pass = 0
	if dice == "d20" then
		for r = 1, 20 do
			if r == 20 or (r ~= 1 and r + mod >= target) then
				pass += 1
			end
		end
		return pass / 20
	end
	for a = 1, 6 do
		for b = 1, 6 do
			if (a == 6 and b == 6) or (not (a == 1 and b == 1) and a + b + mod >= target) then
				pass += 1
			end
		end
	end
	return pass / 36
end

-- "persuade" -> "Persuade", "half_truth" -> "Half truth".
local function skill_title(skill: string): string
	local s = string.gsub(skill, "_", " ")
	return string.upper(string.sub(s, 1, 1)) .. string.sub(s, 2)
end

-- A name as a fact's: "Old Brannoc" -> "old_brannoc".
local function fact_name(name: string): string
	return (string.gsub(string.lower(name), "[^%w]+", "_"))
end

-- "PERSUADE 8 · 72%" (what a ring's label shows under its option).
local function check_label(spec: any): string
	if spec.dice == "rpg" then
		local head = `{string.upper(skill_title(spec.skill))} {text_of(spec.difficulty)} · {math.floor(spec.chance * 100 + 0.5)}%`
		return if spec.red then `RED · {head}` else head
	end
	local head = `{string.upper(skill_title(spec.skill))} {text_of(spec.target)} · {math.floor(spec.chance * 100 + 0.5)}%`
	return if spec.red then `RED · {head}` else head
end

-- "Persuade 8: rolled 3 + 5, +2 = 10, success".
local function roll_text(r: any): string
	local head = `{skill_title(r.skill)} {text_of(r.target)}`
	local result = if r.passed then "success" else "failure"
	if r.chance ~= nil then
		-- rpg.check's chance, rolled on d100.
		head = `{skill_title(r.skill)} {text_of(r.difficulty or r.target)}`
		if #r.dice == 0 then
			return `{head}: {result}{if r.how == "forced" then " (decided, not rolled)" else ""}`
		end
		return `{head}: rolled {text_of(r.dice[1])} of 100 against {math.floor(r.chance * 100 + 0.5)}%, {result}`
	end
	if #r.dice == 0 then
		return `{head}: {result}{if r.how == "forced" then " (decided, not rolled)" else ""}`
	end
	local parts = {}
	for i, d in r.dice do
		parts[i] = text_of(d)
	end
	local mod = ""
	if r.modifier > 0 then
		mod = `, +{text_of(r.modifier)}`
	elseif r.modifier < 0 then
		mod = `, -{text_of(-r.modifier)}`
	end
	local why = ""
	if #r.dice == 2 and r.dice[1] == 6 and r.dice[2] == 6 then
		why = " (double six)"
	elseif #r.dice == 2 and r.dice[1] == 1 and r.dice[2] == 1 then
		why = " (double one)"
	elseif #r.dice == 1 and r.dice[1] == 20 then
		why = " (natural 20)"
	elseif #r.dice == 1 and r.dice[1] == 1 then
		why = " (natural 1)"
	end
	return `{head}: rolled {table.concat(parts, " + ")}{mod} = {text_of(r.total)}{why}, {result}`
end

-- ------------------------------------------------------------------- conversations

local Run = setmetatable({}, { __index = Ops })
Run.__index = Run

local ORDER: { any } = {}

local function speaker_style(c: any, name: string?): any
	local out: any = { name = name or "", side = "left" }
	if name ~= nil then
		local style = (c.opts.speakers and c.opts.speakers[name]) or D.speakers[name]
		if type(style) == "table" then
			for k, v in style do
				out[k] = v
			end
		end
		-- The name as shown, in the language shown (translate.rs's `name:` rows).
		if out.name == name and name ~= "" then
			out.name = name_of(name)
		end
	end
	return out
end

function Run:load()
	local v = if self.mod then version_of(self.path) else -1
	if self.mod == nil or v ~= self.ver then
		local m, ver, name = module_of(self.path)
		self.mod, self.ver, self.path = m, ver, name
		local by = {}
		for _, n in m.nodes do
			local list = by[n.title]
			if list == nil then
				list = {}
				by[n.title] = list
			end
			table.insert(list, n)
		end
		self.by = by
	end
end

-- The node to run for `title`: of a node group (several nodes with one title and when:
-- headers), the one whose conditions hold that tests the most, the least seen on a tie.
function Run:pick_node(title: string, quiet: boolean?): any
	self:load()
	local list = self.by[title]
	if list == nil then
		fail(`there is no node called '{title}' in {self.path}`)
	end
	if #list == 1 and #list[1].when == 0 then
		return list[1]
	end
	local best, best_score, best_seen = nil, -1, math.huge
	for _, n in list do
		local ok = true
		for _, w in n.when do
			if not w(self, F) then
				ok = false
				break
			end
		end
		if ok then
			local seen = visit(`@{self.path}:{n.line}`, false)
			if n.score > best_score or (n.score == best_score and seen < best_seen) then
				best, best_score, best_seen = n, n.score, seen
			end
		end
	end
	if best == nil and not quiet then
		fail(`no node called '{title}' fits now (every one's when: is false)`)
	end
	return best
end

function Run:run_node(title: string): any
	local n = self:pick_node(title)
	for _, key in n.once do
		once_seen(key, true)
	end
	self.node = title
	self.node_line = n.line
	table.insert(self.taken, title)
	if #self.taken > 64 then
		table.remove(self.taken, 1)
	end
	self.dirty = true
	self.jumps += 1
	if self.jumps > 200 then
		fail("200 jumps with nothing said: is there a loop of <<jump>>s?")
	end
	local r = n.run(self, F)
	visit(title, true)
	visit(`@{self.path}:{n.line}`, true)
	return r
end

-- Runs a node and the nodes it jumps to.
function Run:go(title: string): any
	local r = self:run_node(title)
	while type(r) == "table" and r.jump ~= nil do
		r = self:run_node(r.jump)
	end
	return r
end

function Run:jump(title: string): any
	return { jump = title }
end

function Run:stop(): any
	return STOP
end

function Run:back(): any
	return BACK
end

-- `<<detour Node>>`: runs it, then carries on here (unless it stops the conversation).
function Run:detour(title: string): any
	local here, here_line = self.node, self.node_line
	local r = self:go(title)
	self.node, self.node_line = here, here_line
	self.dirty = true
	if r == STOP then
		return STOP
	end
	return nil
end

-- The transcript the editor shows (the last 60 lines and picks).
function Run:remember(entry: any)
	table.insert(self.said, entry)
	if #self.said > 60 then
		table.remove(self.said, 1)
	end
end

-- The line's stable id (the key of its voice): `<file>:<node>:<#line: tag, else L<n>>`
-- (lines.rs gives every line a #line: tag).
function Run:line_id(l: any): string
	local tag = nil
	for _, t in l.tags or {} do
		tag = tag or string.match(t, "^line:(.+)$")
	end
	return `{self.path or ""}:{self.node or ""}:{tag or `L{l.line or 0}`}`
end

-- Tells the world `l` is said now (who shows and voices lines: faces, voices, subtitles).
function Run:speak(l: any, kind: string, secs: number)
	if l == nil or l == self.spoken or (l.text or "") == "" then
		return
	end
	self.spoken = l
	speak(self.id, l.speaker, l.text, kind, l.tags, self:line_id(l), secs, self.owner)
end

-- A said text in the language shown, its values filled in: `id` is its id in the
-- translation tables (translate.rs), `src` the text as written, `vals` its {expressions}'
-- values in order.
function Run:tr(id: string, src: string, vals: { string }?): string
	return tr(id, src, vals)
end

function Run:line(speaker: string?, text: string, tags: any, n: number)
	self.jumps = 0
	if speaker == "_" then
		-- `_: line`: said by whoever you are talking to (shared greetings and topics).
		speaker = if self.owner then self.owner.name else nil
	end
	if self.scene then
		-- A scene's line waits for the player to be within earshot of its speaker, and the
		-- conversation screen (options) closes.
		self:hide()
		self:hear(speaker)
	end
	local l = { speaker = speaker, text = text, tags = tags, line = n }
	self.last = l
	self:remember({ speaker = speaker, text = text, line = n })
	self.dirty = true
	if self.walking then
		-- story.walk: what was said, nothing shown or voiced.
		table.insert(self.walking.lines, { path = self.path, line = n })
		return
	end
	if self.bark or self.scene then
		-- Over the speaker's head while play goes on, then the next line (as Valve's
		-- follow-ups go once a line is said).
		local secs = math.clamp(1.1 + 0.05 * #text, 1.6, 6) * (self.pace or 1)
		bark_say(self.id, speaker or "", text, secs, self.owner)
		self:speak(l, if self.bark then "bark" else "conversation", secs)
		say(`  ({speaker or "?"}) {text}`)
		yield(PAUSE, "real", secs)
		return
	end
	if self.ui then
		table.insert(self.buf, l)
	else
		say(if speaker then `{speaker}: {text}` else text)
		self:speak(l, "conversation", 0)
		if self.opts.step then
			-- One line at a time: on until a pick (story.choose with index 0 continues).
			yield(PAUSE, "reading")
		end
	end
end

-- A scene's line waits until the player is within earshot of its speaker (when the speaker
-- and the player are in the world; earshot 0 never waits).
function Run:hear(speaker: string?)
	local m = tonumber(self.opts.earshot) or 14
	local who = speaker or (self.owner and self.owner.name)
	if m <= 0 or who == nil or who == "" then
		return
	end
	if not direct("player") or not direct("exists", who) or story_near(who, m) then
		return
	end
	self.earshot_of = who
	self.dirty = true
	yield(PAUSE, "earshot", function()
		return not direct("exists", who) or story_near(who, m)
	end)
	self.earshot_of = nil
end

-- The conversation screen (the UI module's): the lines said since it last showed, as one
-- conversation the player reads through; then the options (each leads to a line of the
-- player's, which tells the runner the pick) or a blank line to wait on ("h").
function Run:show(choices: { string }?, hold: boolean, checks: any?)
	local lines = self.buf
	self.buf = {}
	if #lines == 0 then
		-- Options straight after a pick or a command: the last line again, over them.
		lines = { self.last or { text = "" } }
	end
	local speakers: any = {}
	local nodes: any = {}
	local function key_of(name: string?): string
		local k = name or "_"
		if speakers[k] == nil then
			speakers[k] = speaker_style(self, name)
		end
		return k
	end
	for i, l in lines do
		nodes[`l{i}`] = {
			speaker = key_of(l.speaker),
			text = l.text,
			next = if i < #lines then `l{i + 1}` else nil,
		}
	end
	local last = nodes[`l{#lines}`]
	if choices then
		local me: any = { name = D.player.name or "You", side = "right" }
		for k, v in D.player do
			me[k] = v
		end
		me.side = "right"
		speakers.__player = me
		local list = {}
		for i, t in choices do
			list[i] = { text = t, next = `p{i}` }
			nodes[`p{i}`] = { speaker = "__player", text = t }
			-- A check: the screen shows its odds and rolls them; a failure goes to f<i>.
			local spec = checks and checks[i]
			if spec then
				list[i].tag = `{skill_title(spec.skill)} {text_of(spec.target)}{if spec.red then " · red" else ""}`
				list[i].chance = spec.chance
				list[i].fail = `f{i}`
				nodes[`f{i}`] = { speaker = "__player", text = t }
			end
		end
		last.choices = list
	elseif hold then
		last.next = "h"
		nodes.h = { speaker = last.speaker, text = "" }
	end
	self.lines_shown = lines
	self.shown = true
	-- The conversation camera frames whoever you talk with (when the animation module has it).
	local with = self.owner and self.owner.name
	if not self.camera_on and not self.scene and with and with ~= "" then
		self.camera_on = direct("camera", with) == "anim"
	end
	call_api("ui.show", {
		screen = "dialogue",
		tree = { start = "l1", speakers = speakers, nodes = nodes },
	})
end

function Run:hide()
	if self.shown then
		self.shown = false
		pcall(call_api, "ui.hide", { screen = "dialogue" })
	end
end

-- Waits until the player has read the lines said so far (before a command or a wait).
function Run:read_first()
	if self.ui and #self.buf > 0 then
		self:show(nil, true)
		yield(PAUSE, "reading")
	end
end

-- `#spot:name` (or `#fallback`) among an option's tags: its value ("" for a bare tag).
local function tag_value(tags: any, key: string): string?
	if tags == nil then
		return nil
	end
	for _, t in tags do
		if t == key then
			return ""
		end
		local v = string.match(t, "^" .. key .. ":(.+)$")
		if v then
			return v
		end
	end
	return nil
end

-- Options with `#spot:name` tags are picked by walking there (spots.rs): the lines said
-- before them read first, the last stays up as the speaker's bubble, the player walks. The
-- option picked (from 1), or nil when they show as a menu after all.
function Run:walk(items: { any }, texts: { string }, checks: any): number?
	if self.walking then
		-- story.walk picks like a menu.
		self.spot_opts, self.watch, self.barks_node = nil, nil, nil
		return nil
	end
	local list = {}
	local any = false
	for n, it in items do
		local spot = tag_value(it.tags, "spot")
		list[n] = {
			text = texts[n],
			spot = spot,
			fallback = tag_value(it.tags, "fallback") ~= nil,
			check = if checks[n] then check_label(checks[n]) else nil,
		}
		any = any or spot ~= nil
	end
	local o = self.spot_opts or {}
	local watch = self.watch or {}
	local barks = self.barks_node
	self.spot_opts, self.watch, self.barks_node = nil, nil, nil
	if not any then
		return nil
	end
	local prompt = self.last
	if self.ui then
		prompt = table.remove(self.buf) or self.last
		if #self.buf > 0 then
			self:show(nil, true)
			yield(PAUSE, "reading")
		end
		self.buf = {}
		self:hide()
	end
	local spec = {
		options = list,
		prompt = { speaker = prompt and prompt.speaker, text = prompt and prompt.text or "" },
		time = o.time,
		slow = o.slow,
		watch = if #watch > 0 then watch else nil,
	}
	local id, why = spots_begin(self.id, spec, self.opts.chooser, self.owner)
	if id == nil then
		warn_log(`{self.path}: {why}; the options show as a menu`)
		return nil
	end
	self.spots = id
	self.walk_barks = barks
	if not self.ui then
		say("  (walk to one)")
		for n, it in list do
			say(
				`  {n}. {it.text}{if it.spot then ` [{it.spot}]` else ""}{if it.fallback then " (fallback)" else ""}`
					.. (if it.check then `  [{it.check}]` else "")
			)
		end
	end
	self.dirty = true
	local i = yield(PAUSE, "spots", #texts, id)
	self.spots = nil
	self.walk_barks, self.bark_next = nil, nil
	self.walked = id
	spots_end(id, i)
	return i
end

-- Something happened in a walk-to choice with `<<barks Node>>`: the node's best fit is said
-- as barks. One at a time: a moment while one is being said waits (only the newest).
function Run:moment(kind: string)
	if self.walk_barks == nil then
		return
	end
	local b = self.barking
	if b and not b.done then
		self.bark_next = kind
		return
	end
	self.bark_next = nil
	self.barking = D.bark(self.path, self.walk_barks, {
		owner = self.owner,
		chooser = self.opts.chooser,
		moment = kind,
		choice = self.spots,
	})
end

-- A script's word when the player steps into a spot: the owner's `on_spot_near(name)` runs,
-- and what it returns (text) is the speaker's new line over their head.
function Run:near_spot(id: number, name: string)
	local s = self.owner and self.owner.script
	local m = s and s.on_spot_near
	if type(m) ~= "function" then
		return
	end
	local ok, said = pcall(m, s, name)
	if not ok then
		warn_log(`{self.path}: on_spot_near: {said}`)
	elseif type(said) == "string" then
		spots_say(id, said)
	end
end

local Options = {}
Options.__index = Options

function Run:options(): any
	return setmetatable({ c = self, items = {} }, Options)
end

function Options:add(text: string, ok: any, key: string?, tags: any, n: number, body: () -> any)
	if ok and (key == nil or not once_seen(key, false)) then
		table.insert(self.items, { text = text, key = key, tags = tags, line = n, body = body })
	end
end

-- The chooser's skill: dialogue.checks.skill's answer, or the fact $skill_<name> (0).
function Run:skill(name: string): number
	local f = D.checks.skill
	if type(f) == "function" then
		local ok, v = pcall(f, name, self.opts.chooser)
		if not ok then
			warn_log(`dialogue.checks.skill: {v}`)
		elseif tonumber(v) then
			return tonumber(v) :: number
		end
	end
	return tonumber(F[`skill_{name}`]) or 0
end

-- An option's skill check (`#check:skill:difficulty`, `#red`, `#each`) as it stands now: the odds and
-- everything in them; { shut } for a failed white check until the skill is higher, { gone }
-- for a red one rolled before; nil without a check.
function Run:check_of(it: any): any
	local raw = tag_value(it.tags, "check")
	if raw == nil then
		return nil
	end
	local skill, dc = string.match(raw, "^([%w_]+):(%-?[%d%.]+)$")
	local difficulty = tonumber(dc)
	if skill == nil or difficulty == nil then
		fail(`#check:{raw}: write #check:skill:difficulty, like #check:persuade:8`)
	end
	local red = tag_value(it.tags, "red") ~= nil
	local key = `{self.path}:{it.line}`
	-- `#each`: rolled anew with each person (a lie to one villager is no lie to the next), kept
	-- by whose conversation it is.
	if tag_value(it.tags, "each") ~= nil then
		local o = rawget(self, "owner")
		key = `{key}@{if o ~= nil then o.name else ""}`
	end
	local value = self:skill(skill)
	local rec = check_get(key)
	if type(rec) == "table" then
		if rec.red then
			return { gone = true }
		elseif rec.shut ~= nil and value <= num(rec.shut) then
			return { shut = true, skill = skill, above = num(rec.shut) }
		end
	end
	local st = settings_now()
	local dice = st.dice
	if dice == "auto" then
		dice = if has_api("rpg.check") then "rpg" else "2d6"
	end
	-- The RPG's skills run 0..100: the built-in bonuses (regard, luck, difficulty) count 5
	-- times as much there.
	local scale = if dice == "rpg" then 5 else 1
	local bonuses = {}
	for _, b in self.bonuses or {} do
		if b.skill == skill or b.skill == "all" then
			table.insert(bonuses, { n = b.n, why = b.why })
		end
	end
	local game = D.checks.bonuses
	if type(game) == "function" then
		local ok, list = pcall(game, skill, self.opts.chooser)
		if not ok then
			warn_log(`dialogue.checks.bonuses: {list}`)
		elseif type(list) == "table" then
			for _, b in list do
				local n = tonumber(b[1] or b.n)
				if n and n ~= 0 then
					table.insert(bonuses, { n = n, why = text_of(b[2] or b.why or "Bonus") })
				end
			end
		end
	end
	local who = self.last and self.last.speaker
	if who then
		local r = tonumber(F[`regard_{fact_name(who)}`])
		if r and r ~= 0 then
			table.insert(bonuses, { n = r * scale, why = `{who}'s regard for you` })
		else
			-- What the game's reputation says they think of you (Round 48, standing.rs), as
			-- Kingdom Come counts reputation in speech: "Maud distrusts you -1".
			local t = tonumber(story_info("regard", who, "tier")) or 0
			if t ~= 0 then
				table.insert(bonuses, { n = t * scale, why = `{who} {text_of(story_info("regard", who, "words"))}` })
			end
		end
	end
	-- A lie told in a disguise (Round 51, disguise.rs) counts how good it is, as Hitman's
	-- better outfits hold up longer: -2 for a poor one to +2 for a fine one.
	if skill == "lie" then
		local what = text_of(story_info("disguise", nil, "on"))
		if what ~= "" then
			local q = tonumber(story_info("disguise", nil, "quality")) or 0.5
			local n = math.floor((q - 0.5) * 4 + 0.5)
			if n ~= 0 then
				local how = if n > 0 then "A good" else "A poor"
				table.insert(bonuses, { n = n * scale, why = `{how} {what} disguise` })
			end
		end
	end
	-- `#doubt`: shaking a witness's account (Round 52, case.rs) is easier the more of the Rule
	-- of 15 it breaks: +2 if they stood too far off to know a face, +2 if it was too dark.
	if tag_value(it.tags, "doubt") ~= nil then
		local o = rawget(self, "owner")
		if o ~= nil then
			local m = tonumber(story_info("case", o, "from_m")) or 0
			local lux = tonumber(story_info("case", o, "lux")) or 0
			if m > 15 then
				table.insert(bonuses, { n = 2 * scale, why = `{math.floor(m + 0.5)} m off` })
			end
			if lux < 15 then
				local l = if lux < 1 then string.format("%.2f", lux) else tostring(math.floor(lux + 0.5))
				table.insert(bonuses, { n = 2 * scale, why = `{l} lux` })
			end
		end
	end
	-- `#hearsay`: setting someone right about a word going round (Round 53, rumour.rs) is
	-- easier the further they are from whoever saw it (+1 a telling past the first, up to +3),
	-- and +2 when the player knows one who told it spoke from spite.
	if tag_value(it.tags, "hearsay") ~= nil then
		local o = rawget(self, "owner")
		if o ~= nil then
			local hops = tonumber(story_info("rumour", o, "hops")) or 0
			local n = math.min(math.max(hops - 1, 0), 3)
			if n > 0 then
				local said = ({ "Second", "Third", "Fourth", "Fifth" })[math.min(hops, 4)] or "Fifth"
				table.insert(bonuses, { n = n * scale, why = `{said}-hand talk` })
			end
			local spite = text_of(story_info("rumour", o, "spite_behind"))
			if spite ~= "" then
				table.insert(bonuses, { n = 2 * scale, why = `{spite} spoke from spite` })
			end
		end
	end
	if st.luck then
		local l = luck_op("get")
		if l > 0 then
			table.insert(bonuses, { n = l * scale, why = "Luck" })
		end
	end
	local target = difficulty + st.shift * scale
	if dice == "rpg" then
		-- engine_rpg's rule (skill, Presence, opinion...): its chance and its parts, with
		-- the conversation's own bonuses taken off the difficulty.
		local sum = 0
		for _, b in bonuses do
			sum += b.n
		end
		local speaker = if self.owner then self.owner.name else (who or "")
		local opinion = tonumber(F[`opinion_{fact_name(speaker)}`])
		local chooser = self.opts.chooser
		local ok, res = pcall(call_api, "rpg.check", {
			skill = skill,
			difficulty = target - sum,
			speaker = speaker,
			chooser = if chooser then chooser.name else nil,
			opinion = opinion,
		})
		if not ok then
			fail(`rpg.check: {res}`)
		end
		local parts = {}
		for _, p in (res and res.parts) or {} do
			table.insert(parts, { n = tonumber(p.value) or 0, why = text_of(p.why or "") })
		end
		for _, b in bonuses do
			table.insert(parts, b)
		end
		return {
			skill = skill,
			difficulty = difficulty,
			target = target,
			value = value,
			bonuses = parts,
			mod = sum,
			dice = "rpg",
			chance = math.clamp(tonumber(res and res.chance) or 0, 0, 1),
			red = red,
			key = key,
		}
	end
	local mod = value
	for _, b in bonuses do
		mod += b.n
	end
	return {
		skill = skill,
		difficulty = difficulty,
		target = target,
		value = value,
		bonuses = bonuses,
		mod = mod,
		dice = dice,
		chance = chance_of(dice, mod, target),
		red = red,
		key = key,
	}
end

-- Rolls an option's check (or takes `forced`, or the result the conversation screen rolled),
-- remembers it (a red check is gone, a failed white one shut), and shows it: in the log, and
-- over the ring of a choice walked to (`choice`, option `i`) for a moment.
function Run:settle(spec: any, text: string, forced: boolean?, screen: boolean?, choice: number?, i: number)
	local r = {
		skill = spec.skill,
		option = text,
		dice = {},
		modifier = spec.mod,
		total = spec.mod,
		target = spec.target,
		passed = false,
		how = "",
	}
	if spec.dice == "rpg" then
		r.chance, r.difficulty = spec.chance, spec.difficulty
	end
	if forced ~= nil then
		r.passed, r.how = forced, "forced"
	elseif screen ~= nil then
		r.passed, r.how = screen, "screen"
	elseif spec.dice == "rpg" then
		local d = math.random(1, 100)
		r.dice, r.total = { d }, d
		r.passed = d <= math.floor(spec.chance * 100 + 0.5)
	elseif spec.dice == "d20" then
		local d = math.random(1, 20)
		r.dice, r.total = { d }, d + spec.mod
		r.passed = d == 20 or (d ~= 1 and r.total >= spec.target)
	else
		local a, b = math.random(1, 6), math.random(1, 6)
		r.dice, r.total = { a, b }, a + b + spec.mod
		r.passed = (a == 6 and b == 6) or (not (a == 1 and b == 1) and r.total >= spec.target)
	end
	if spec.red then
		check_set(spec.key, { red = true })
	elseif r.passed then
		check_set(spec.key, nil)
	else
		check_set(spec.key, { shut = spec.value })
	end
	luck_op(if r.passed then "pass" else "fail")
	self.passed = r.passed
	self.last_roll = r
	if self.walking then
		-- story.walk: the RPG and the quests hear nothing.
		table.insert(self.walking.picked, if r.passed then "(passed)" else "(failed)")
		return
	end
	-- The RPG raises the skill by use; quests hear of it (story event check).
	if has_api("rpg.use_skill") then
		local ok, err = pcall(call_api, "rpg.use_skill", {
			skill = spec.skill,
			difficulty = spec.difficulty,
			success = r.passed,
		})
		if not ok then
			warn_log(`rpg.use_skill: {err}`)
		end
	end
	-- A lie is a deed the party sees (Round 54, companion.rs): each member weighs deceit.
	if spec.skill == "lie" then
		pcall(call_api, "story.companion", { act = "deed", deed = "deceit" })
	end
	story_event({
		kind = "check",
		target = if self.owner then self.owner.name else "",
		data = { skill = spec.skill, passed = r.passed, red = spec.red, difficulty = spec.difficulty },
	})
	local said = roll_text(r)
	self:remember({ text = said, roll = true, passed = r.passed })
	self.dirty = true
	if not self.ui then
		say(`  [{said}]`)
	end
	if choice ~= nil then
		spots_roll(choice, i, if r.passed then "SUCCESS" else "FAILURE", said, r.passed)
		self:report()
		yield(PAUSE, "real", 1.6)
	end
end

-- Shows the options that are open and runs the one picked (nothing when none is open). An
-- option with a check rolls it once picked; `passed()` is how it went.
function Options:pick(): any
	local c = self.c
	if c.bark then
		fail("a bark can't have options (it is said while the player walks)")
	end
	local items, checks, infos, shut = {}, {}, {}, {}
	for _, it in self.items do
		local spec = c:check_of(it)
		if spec and spec.gone then
			-- A red check rolled before: that moment passed.
		elseif spec and spec.shut then
			table.insert(shut, { text = it.text, skill = spec.skill, above = spec.above })
		else
			table.insert(items, it)
			if spec then
				checks[#items] = spec
				table.insert(infos, {
					option = #items,
					skill = spec.skill,
					difficulty = spec.difficulty,
					target = spec.target,
					value = spec.value,
					bonuses = (function()
						local out = {}
						for k, b in spec.bonuses do
							out[k] = { b.n, b.why }
						end
						return if #out > 0 then out else nil
					end)(),
					dice = spec.dice,
					chance = spec.chance,
					red = spec.red,
				})
			end
		end
	end
	c.bonuses = nil
	c.shut_now = if #shut > 0 then shut else nil
	if #items == 0 then
		c.dirty = true
		return nil
	end
	local texts = {}
	for i, it in items do
		texts[i] = it.text
	end
	c.options_now = texts
	c.checks_now = if #infos > 0 then infos else nil
	c.dirty = true
	c.walked = nil
	local i = c:walk(items, texts, checks)
	if c.walking then
		for _, it in items do
			table.insert(c.walking.lines, { path = c.path, line = it.line })
		end
	end
	if i == nil then
		if c.ui then
			c:show(texts, false, checks)
		elseif not c.walking then
			for n, t in texts do
				say(`  {n}. {t}{if checks[n] then `  [{check_label(checks[n])}]` else ""}`)
			end
		end
		i = yield(PAUSE, "options", #texts)
	end
	c.options_now = nil
	c.checks_now = nil
	c.shut_now = nil
	c.jumps = 0
	c.dirty = true
	local it = items[i]
	if it.key then
		once_seen(it.key, true)
	end
	c.picked = it.text
	c:remember({ text = it.text, choice = true, line = it.line })
	if not c.ui and not c.walking then
		say(`  > {it.text}`)
	end
	local forced, screen = c.forced, c.screen_result
	c.forced, c.screen_result = nil, nil
	local spec = checks[i]
	if spec then
		if forced == nil and D.checks.next ~= nil then
			forced = D.checks.next == true
			D.checks.next = nil
		end
		c:settle(spec, it.text, forced, screen, c.walked, i)
	end
	return it.body()
end

local Group = {}
Group.__index = Group

function Run:group(): any
	return setmetatable({ c = self, items = {} }, Group)
end

function Group:add(ok: any, score: number, key: string?, n: number, body: () -> any)
	if ok and (key == nil or not once_seen(key, false)) then
		table.insert(self.items, { score = score, key = key, line = n, body = body })
	end
end

-- A line group (`=>` lines): the one whose condition tests the most, the least seen on a tie.
function Group:run(): any
	local c = self.c
	local best, best_score, best_seen = nil, -1, math.huge
	for _, it in self.items do
		local seen = visit(`@{c.path}:{it.line}`, false)
		if it.score > best_score or (it.score == best_score and seen < best_seen) then
			best, best_score, best_seen = it, it.score, seen
		end
	end
	if best == nil then
		return nil
	end
	if best.key then
		once_seen(best.key, true)
	end
	visit(`@{c.path}:{best.line}`, true)
	return best.body()
end

-- Built-in commands: cutscene, quest, emit, hide. `c` is the conversation.
local Commands: { [string]: (c: any, ...any) -> any } = {
	-- `<<cutscene cutscenes/bridge>>` plays it (the screen hidden) and waits for its end;
	-- `<<cutscene path nowait>>` carries on at once.
	cutscene = function(c, path: string, how: string?): any
		c:hide()
		local h = cutscenes.play(path, if c.owner then { at = c.owner } else nil)
		if how ~= "nowait" then
			return function()
				return h.done
			end
		end
		return nil
	end,
	-- `<<quest start sealed_bridge>>`, `<<quest complete id>>`, `<<quest fail id>>`, and
	-- `<<quest stage id name>>` (into that stage).
	quest = function(_, what: string, id: string, stage: string?): any
		if what == "stage" then
			if stage == nil then
				fail(`<<quest stage {id}>>: name the stage, <<quest stage {id} name>>`)
			end
			quest_ctl("set_stage", id, text_of(stage))
			return nil
		end
		if what ~= "start" and what ~= "complete" and what ~= "fail" then
			fail(`<<quest {what}>>: write <<quest start id>>, <<quest complete id>>, <<quest fail id>> or <<quest stage id name>>`)
		end
		quest_ctl(what, id)
		return nil
	end,
	-- `<<emit signal values...>>`: the script that started the conversation emits a signal.
	emit = function(c, signal: string, ...: any): any
		local s = c.owner and c.owner.script
		if s == nil then
			fail("<<emit>> needs a conversation started by a script (dialogue.start)")
		end
		s:emit(signal, ...)
		return nil
	end,
	-- `<<hide>>`: hides the conversation screen until the next line.
	hide = function(c): any
		c:hide()
		return nil
	end,
	-- `<<talk>>`: the shared way to talk to someone: their greeting, then their topics.
	talk = function(c): any
		c:greet()
		c:topics_menu()
		return nil
	end,
	-- `<<greet>>`: the best Greeting node of this file and dialogue/shared/ (a node group
	-- across files: the one whose when: tests the most; this file's first on a tie).
	greet = function(c): any
		c:greet()
		return nil
	end,
	-- `<<topics>>`: every node with a topic: header in this file and dialogue/shared/
	-- whose when: holds, as options, and Goodbye; back to the list after each topic.
	topics = function(c): any
		c:topics_menu()
		return nil
	end,
	-- `<<event kind key value ...>>`: a story event (quests start and count from them).
	event = function(c, kind: string, ...: any): any
		local ev: any = { kind = text_of(kind), data = {} }
		local args = { ... }
		for i = 1, #args, 2 do
			local k, v = text_of(args[i]), args[i + 1]
			if k == "actor" or k == "target" or k == "place" or k == "item" then
				ev[k] = text_of(v)
			elseif k == "amount" then
				ev.amount = tonumber(v)
			else
				ev.data[k] = v
			end
		end
		if ev.target == nil and c.owner then
			ev.target = c.owner.name
		end
		story_event(ev)
		return nil
	end,
	-- Services (engine_rpg's, when it is there; ok() says whether it worked):
	-- `<<trade>>` opens the speaker's trade screen and waits until it closes.
	trade = function(c): any
		return c:service("rpg.trade", { merchant = c.owner and c.owner.name }, true)
	end,
	-- `<<train persuasion>>` (or `<<train>>` for the trainer's own list).
	train = function(c, skill: string?, points: number?): any
		local name = if skill ~= nil then text_of(skill) else nil
		if name == nil and c.owner then
			-- The trainer's own skill (the first they teach).
			local list = story_info("field", c.owner, "Trainer.skills")
			name = if type(list) == "table" then list[1] else nil
		end
		return c:service("rpg.train", {
			trainer = c.owner and c.owner.name,
			skill = name,
			points = tonumber(points),
		}, true)
	end,
	-- `<<rent_room 10>>`: a bed for the night, for that many chits.
	rent_room = function(c, price: number?): any
		return c:service("rpg.rent_room", {
			price = tonumber(price) or 10,
			innkeeper = c.owner and c.owner.name,
		}, false)
	end,
	-- `<<pay 20>>`: the player pays (ok() false when they can't).
	pay = function(c, amount: number): any
		return c:service("rpg.pay", { amount = tonumber(amount) or 0, to = c.owner and c.owner.name }, false)
	end,
	-- The law (bounty.rs): `<<pay_bounty>>` pays what is owed in the region (the stolen goods
	-- go back; ok() false without the chits), `<<go_to_jail>>` the lockup (the days pass),
	-- `<<let_off>>` the watchman lets it go, `<<resist>>` the player runs (more owed, and the
	-- hue goes on). All but resist settle it with the villagers. From sanctuary (Round 44)
	-- `<<abjure>>` confesses and leaves the region: the goods and chits forfeit, a day to be
	-- gone, barred after. `<<pardon>>` (a quest's reward, a lord's letter) clears the bounty
	-- and any bar, in the region they are in or `<<pardon "Halfbell">>`.
	pay_bounty = function(c): any
		return c:service("story.law", { act = "pay" }, false)
	end,
	go_to_jail = function(c): any
		return c:service("story.law", { act = "jail" }, false)
	end,
	let_off = function(c): any
		return c:service("story.law", { act = "let_off" }, false)
	end,
	resist = function(c): any
		return c:service("story.law", { act = "resist" }, false)
	end,
	abjure = function(c): any
		return c:service("story.law", { act = "abjure" }, false)
	end,
	pardon = function(c, region: any): any
		if region == nil then
			return c:service("story.law", { act = "pardon" }, false)
		end
		return c:service("story.law", { act = "pardon", region = text_of(region) }, false)
	end,
	-- The night watch's question (Round 45): `<<answer_watch>>` he lets them pass,
	-- `<<bribe_watch>>` a few chits and he saw nobody (ok() false without them),
	-- `<<hold_till_morning>>` he holds them in the lockup till first light.
	answer_watch = function(c): any
		return c:service("story.law", { act = "answer" }, false)
	end,
	bribe_watch = function(c): any
		return c:service("story.law", { act = "bribe" }, false)
	end,
	hold_till_morning = function(c): any
		return c:service("story.law", { act = "hold" }, false)
	end,
	-- `<<spend_pass>>`: the forged pass shown to the watch (the RPG's keepsake, once: ok()
	-- false when it is spent or not carried; the fact forged_pass is 1 while it is).
	spend_pass = function(c): any
		return c:service("rpg.spend_pass", { at = "the night watch" }, false)
	end,
	-- The fence (Round 46): `<<fence_known>>` she knows them now, `<<fence_wary>>` she won't
	-- hear of it for a day, `<<fence_open>>` she is the RPG's fence for the `<<trade>>` that
	-- follows (ok() false with hot goods on them she won't touch yet) and `<<fence_close>>`
	-- after it; `<<return_goods "reward">>` gives the speaker back what was stolen from them
	-- for a quarter of its worth, `<<return_goods>>` for nothing.
	fence_known = function(c): any
		return c:service("story.law", { act = "fence_known", fence = c.owner and c.owner.name }, false)
	end,
	fence_wary = function(c): any
		return c:service("story.law", { act = "fence_wary", fence = c.owner and c.owner.name }, false)
	end,
	fence_open = function(c): any
		return c:service("story.law", { act = "fence_open", fence = c.owner and c.owner.name }, false)
	end,
	fence_close = function(c): any
		return c:service("story.law", { act = "fence_close" }, false)
	end,
	-- Robbed on the road (Round 49): `<<report_robbery>>` tells the watchman (the speaker) of
	-- the latest robbery (he goes for a robber near enough), `<<collect_goods>>` takes what
	-- the watch took off a robber, `<<region_answers>>` takes what a region pays for a robbery
	-- it didn't take the robber for in time; of the robber (the speaker), `<<give_back>>`
	-- they give back all they took and `<<buy_back>>` they sell the thing back for its worth
	-- (ok() false when it didn't happen); `<<fight>>` below.
	report_robbery = function(c): any
		return c:service("story.law", { act = "report_robbery", guard = c.owner and c.owner.name }, false)
	end,
	collect_goods = function(c): any
		return c:service("story.law", { act = "collect_goods" }, false)
	end,
	region_answers = function(c): any
		return c:service("story.law", { act = "region_answers" }, false)
	end,
	give_back = function(c): any
		return c:service("story.law", { act = "give_back", robber = c.owner and c.owner.name }, false)
	end,
	buy_back = function(c): any
		return c:service("story.law", { act = "buy_back", robber = c.owner and c.owner.name }, false)
	end,
	-- `<<fight>>`: the speaker sets on the player (NPC AI's attack order).
	fight = function(c): any
		return c:service("story.law", { act = "fight", robber = c.owner and c.owner.name }, false)
	end,
	-- Bouts (Round 50): `<<bout_again>>` fights the last bout again, the speaker its
	-- referee (ok() false when it can't be: why() says); `<<yield_bout>>` the player gives up
	-- the bout going on.
	bout_again = function(c): any
		return c:service("story.bout", { act = "again", referee = c.owner and c.owner.name }, false)
	end,
	yield_bout = function(c): any
		return c:service("story.bout", { act = "yield" }, false)
	end,
	-- Disguises (Round 51): `<<disguise watch 0.6>>` the player puts on a disguise (what it is,
	-- how good: the game's word when the clothes go on), `<<undisguise>>` takes it off;
	-- `<<disguise_talked>>` a lie talked the speaker past their "Do I know you?" (one of the
	-- wearing's three chances), `<<disguise_seen>>` they saw through it.
	disguise = function(c, what: any, quality: any): any
		return c:service("story.disguise", { as = text_of(what), quality = tonumber(quality) or 0.5 }, false)
	end,
	undisguise = function(c): any
		return c:service("story.disguise", { act = "off" }, false)
	end,
	disguise_talked = function(c): any
		return c:service("story.disguise", { act = "talked", who = c.owner and c.owner.name }, false)
	end,
	disguise_seen = function(c): any
		return c:service("story.disguise", { act = "seen", who = c.owner and c.owner.name }, false)
	end,
	-- Cases (Round 52): `<<case_asked>>` the player asked the speaker where they stood and
	-- when; `<<case_doubt>>` the speaker takes their account back (after a `#doubt` check);
	-- `<<case_find flour>>` the player finds a clue; `<<case_confess>>` the speaker owns up to
	-- the player; `<<case_keep>>` the player keeps it to themselves; to the watch:
	-- `<<case_clear>>` the held one let go (ok() false, why() says, while someone still swears
	-- to it), `<<case_accuse Edda>>` another taken for it (on a clue or their confession),
	-- `<<case_own_up>>` the player owns up to their own crime.
	case_asked = function(c): any
		return c:service("story.case", { act = "asked", who = c.owner and c.owner.name }, false)
	end,
	case_doubt = function(c): any
		return c:service("story.case", { act = "doubt", who = c.owner and c.owner.name }, false)
	end,
	case_find = function(c, clue: any): any
		return c:service("story.case", { act = "find", clue = text_of(clue) }, false)
	end,
	case_confess = function(c): any
		return c:service("story.case", { act = "confess", who = c.owner and c.owner.name }, false)
	end,
	case_keep = function(c): any
		return c:service("story.case", { act = "keep" }, false)
	end,
	case_clear = function(c): any
		return c:service("story.case", { act = "clear", guard = c.owner and c.owner.name }, false)
	end,
	case_accuse = function(c, who: any): any
		return c:service("story.case", { act = "accuse", who = text_of(who), guard = c.owner and c.owner.name }, false)
	end,
	case_own_up = function(c): any
		return c:service("story.case", { act = "own_up", guard = c.owner and c.owner.name }, false)
	end,
	-- Words going round (Round 53): `<<rumour_listen>>` the player hears the speaker's
	-- version; `<<rumour_asked>>` asks who told them; `<<rumour_right>>` sets them right
	-- (after a `#hearsay` check); `<<rumour_tell>>` tells them what the player heard;
	-- `<<rumour_expose>>` shows the reeve (or the watch) that a word came from spite (ok()
	-- false and why() says when the player has traced it to nobody with a grudge).
	rumour_listen = function(c): any
		return c:service("story.rumour", { act = "listen", who = c.owner and c.owner.name }, false)
	end,
	rumour_asked = function(c): any
		return c:service("story.rumour", { act = "asked", who = c.owner and c.owner.name }, false)
	end,
	rumour_right = function(c): any
		return c:service("story.rumour", { act = "right", who = c.owner and c.owner.name }, false)
	end,
	rumour_tell = function(c): any
		return c:service("story.rumour", { act = "tell", who = c.owner and c.owner.name }, false)
	end,
	rumour_expose = function(c): any
		return c:service("story.rumour", { act = "expose", guard = c.owner and c.owner.name }, false)
	end,
	-- Clearing a name (Round 54): `<<purge_ask>>` asks the speaker to swear with the one put
	-- to purgation (ok() whether they will; purge_why() says why); `<<purge_offer_me>>` the
	-- player asks to purge themselves of what common fame says of them; `<<purge_sue>>` puts
	-- the source of a word shown to be spite (or of one purged) to penance.
	purge_ask = function(c): any
		return c:service("story.purge", { act = "ask", who = c.owner and c.owner.name }, false)
	end,
	purge_offer_me = function(c): any
		return c:service("story.purge", { act = "offer", who = "player" }, false)
	end,
	purge_sue = function(c, word: any): any
		return c:service("story.purge", { act = "sue", word = if word ~= nil then text_of(word) else nil }, false)
	end,
	-- Companions (Round 54, the RPG's party): `<<recruit 3>>` takes the speaker on, paid that
	-- many days ahead (ok() whether they came; why() why not); `<<pay_wage 3>>` pays the
	-- speaker more days; `<<dismiss>>` parts with them; `<<approve 5>>` moves the speaker's
	-- approval for what the player chose in talk; `<<party_deed deceit>>` a deed every member
	-- sees, weighed by their likes.
	recruit = function(c, days: any): any
		return c:service("rpg.recruit", { who = c.owner and c.owner.name, days = tonumber(days) or 1 }, false)
	end,
	pay_wage = function(c, days: any): any
		return c:service("rpg.pay_wage", { who = c.owner and c.owner.name, days = tonumber(days) or 1 }, false)
	end,
	dismiss = function(c): any
		return c:service("rpg.dismiss", { who = c.owner and c.owner.name }, false)
	end,
	approve = function(c, delta: any): any
		return c:service("rpg.approve", { who = c.owner and c.owner.name, delta = tonumber(delta) or 0, deed = "story" }, false)
	end,
	party_deed = function(c, deed: any): any
		return c:service("story.companion", { act = "deed", deed = text_of(deed) }, false)
	end,
	-- On the road (Round 55): `<<tell_way>>` the speaker tells the way they were asked (it
	-- becomes known); `<<book_passage>>` passage on the speaker's cart (the fee paid; ok()
	-- false and why() when not), `<<wait_for_cart>>` the hours pass to its leaving;
	-- `<<buy_letter>>` the speaker's letter of conduct, `<<claim_letter>>` what is owed on it
	-- paid by the speaker; `<<bound halfbell>>` the player tells the speaker where they are
	-- bound; `<<name_informer>>` the speaker (a robber of the band) names who sold the road;
	-- `<<accuse_informer>>` the one named held for the court (the speaker the reeve or the
	-- watch); `<<informer_pays>>` / `<<forgive_informer>>` the speaker, named, pays the loss
	-- or is let off.
	tell_way = function(c): any
		return c:service("story.road", { act = "way", who = c.owner and c.owner.name }, false)
	end,
	book_passage = function(c): any
		return c:service("story.road", { act = "book", master = c.owner and c.owner.name }, false)
	end,
	wait_for_cart = function(c): any
		return c:service("story.road", { act = "wait" }, false)
	end,
	buy_letter = function(c): any
		return c:service("story.road", { act = "letter", seller = c.owner and c.owner.name }, false)
	end,
	claim_letter = function(c): any
		return c:service("story.road", { act = "claim", who = c.owner and c.owner.name }, false)
	end,
	bound = function(c, to: any): any
		return c:service("story.road", { act = "bound", who = c.owner and c.owner.name, to = text_of(to) }, false)
	end,
	name_informer = function(c): any
		return c:service("story.road", { act = "named", who = c.owner and c.owner.name }, false)
	end,
	accuse_informer = function(c): any
		return c:service("story.road", { act = "accuse", guard = c.owner and c.owner.name }, false)
	end,
	informer_pays = function(c): any
		return c:service("story.road", { act = "settle", who = c.owner and c.owner.name }, false)
	end,
	forgive_informer = function(c): any
		return c:service("story.road", { act = "forgive", who = c.owner and c.owner.name }, false)
	end,
	-- Market day (Round 56): `<<weigh>>` the player's last purchase weighed against the
	-- standard (the speaker the steward; ok() false and why() when nothing); `<<plead
	-- short_weight>>` / `<<plead forestalling>>` a plea before the market court, sitting at
	-- the cross an hour on; `<<agree_plea>>` the speaker, pleaded against (or not yet), agrees
	-- with the player before the court sits (a licence to agree: the price given back).
	weigh = function(c): any
		return c:service("story.fair", { act = "weigh" }, false)
	end,
	plead = function(c, kind: any): any
		return c:service("story.fair", { act = "plead", kind = text_of(kind) }, false)
	end,
	agree_plea = function(c): any
		return c:service("story.fair", { act = "agree", who = c.owner and c.owner.name }, false)
	end,
	-- The lodge (Round 57): `<<lodge_join>>`, `<<lodge_answer right>>` / `<<lodge_answer
	-- wrong>>` (one of the test's questions), `<<lodge_show test>>` / `<<lodge_show piece>>`
	-- (a piece of the player's make before the wardens), `<<lodge_vouch>>` (the speaker
	-- vouches), `<<lodge_free>>` (the fee and the oath), `<<lodge_dues>>`, `<<lodge_relief>>`,
	-- `<<lodge_order>>` (takes the next contract), `<<lodge_deliver>>` (to the speaker),
	-- `<<lodge_fine pay>>` / `<<lodge_fine refuse>>` (blank work), `<<lodge_named>>` (the
	-- speaker names the false work's maker), `<<lodge_tip>>` (tells the speaker, a warden).
	-- ok() false and why() when not.
	lodge_join = function(c): any
		return c:service("story.guild", { act = "join" }, false)
	end,
	lodge_answer = function(c, right: any): any
		local r = right == true or text_of(right) == "right"
		return c:service("story.guild", { act = "answer", right = r }, false)
	end,
	lodge_show = function(c, kind: any): any
		return c:service("story.guild", { act = "show", kind = text_of(kind) }, false)
	end,
	lodge_vouch = function(c): any
		return c:service("story.guild", { act = "vouch", who = c.owner and c.owner.name }, false)
	end,
	lodge_free = function(c): any
		return c:service("story.guild", { act = "free" }, false)
	end,
	lodge_dues = function(c): any
		return c:service("story.guild", { act = "dues" }, false)
	end,
	lodge_relief = function(c): any
		return c:service("story.guild", { act = "relief" }, false)
	end,
	lodge_order = function(c): any
		return c:service("story.guild", { act = "order" }, false)
	end,
	lodge_deliver = function(c): any
		return c:service("story.guild", { act = "deliver", who = c.owner and c.owner.name }, false)
	end,
	lodge_fine = function(c, how: any): any
		return c:service("story.guild", { act = "fine", pay = text_of(how) ~= "refuse" }, false)
	end,
	lodge_named = function(c): any
		return c:service("story.guild", { act = "named", who = c.owner and c.owner.name }, false)
	end,
	lodge_tip = function(c): any
		return c:service("story.guild", { act = "tip", who = c.owner and c.owner.name }, false)
	end,
	-- The reeve's chase (Round 58): `<<chase_pledge>>` (the speaker stands pledge for the
	-- player), `<<chase_own_up>>`, `<<chase_pay>>` (what the woodmote amerced in the player's
	-- absence), `<<chase_leave deer>>` (the speaker, the lord, gives leave to take one),
	-- `<<chase_tell_leave>>` (to the keeper), `<<chase_buy>>` (venison at the speaker's back
	-- door), `<<chase_tell>>` (tells the keeper who poaches). ok() false and why() when not.
	chase_pledge = function(c): any
		return c:service("story.chase", { act = "pledge", who = c.owner and c.owner.name }, false)
	end,
	chase_own_up = function(c): any
		return c:service("story.chase", { act = "own_up" }, false)
	end,
	chase_pay = function(c): any
		return c:service("story.chase", { act = "pay" }, false)
	end,
	chase_leave = function(c, beast: any): any
		return c:service("story.chase", { act = "leave", beast = text_of(beast), count = 1 }, false)
	end,
	chase_tell_leave = function(c): any
		return c:service("story.chase", { act = "tell_leave" }, false)
	end,
	chase_buy = function(c): any
		return c:service("story.chase", { act = "buy", who = c.owner and c.owner.name }, false)
	end,
	chase_tell = function(c): any
		local who = story_info("chase", nil, "poacher")
		return c:service("story.chase", { act = "tell", who = text_of(who) }, false)
	end,
	-- Strangers (Round 59, stranger.rs): `<<stranger_ask>>` asks the speaker to answer for the
	-- player (ok() false and why() when they won't), `<<stranger_offer>>` the speaker offers
	-- to, `<<stranger_feed>>` bread and cheese, `<<stranger_work>>` work for their keep for
	-- the speaker begun (out of the cell), `<<stranger_sent_on>>` put out on the road,
	-- `<<purse_cleared>>` the word about the purse unsaid by the speaker, `<<letter_send>>`
	-- an answer home with the courier (2 chits).
	stranger_ask = function(c): any
		return c:service("story.stranger", { act = "ask", who = c.owner and c.owner.name }, false)
	end,
	stranger_offer = function(c): any
		return c:service("story.stranger", { act = "offer", who = c.owner and c.owner.name }, false)
	end,
	stranger_feed = function(c): any
		return c:service("story.stranger", { act = "feed" }, false)
	end,
	stranger_work = function(c): any
		return c:service("story.stranger", { act = "work", who = c.owner and c.owner.name }, false)
	end,
	stranger_sent_on = function(c): any
		return c:service("story.stranger", { act = "sent_on", who = c.owner and c.owner.name }, false)
	end,
	purse_cleared = function(c): any
		return c:service(
			"story.stranger",
			{ act = "unsay", word = "the_guests_purse", by = c.owner and c.owner.name, fact = "purse_returned" },
			false
		)
	end,
	letter_send = function(c): any
		return c:service("story.stranger", { act = "letter_send" }, false)
	end,
	-- `<<word_unsaid the_missing_mare mare_cleared>>`: the speaker unsays the word they started
	-- about the player (rumour.rs), and the fact named after it is set.
	word_unsaid = function(c, word: any, fact: any): any
		return c:service(
			"story.stranger",
			{ act = "unsay", word = text_of(word), by = c.owner and c.owner.name, fact = text_of(fact) },
			false
		)
	end,
	-- The toll book (Round 60, warrant.rs): `<<toll_sell>>` sells the player's goods through
	-- the book (ok() false and why() "unwarranted" when nobody warrants them), `<<toll_fence>>`
	-- the speaker (the fence) buys them at a third, `<<toll_vouch>>` the speaker warrants the
	-- player's goods today, `<<toll_trace cloth>>` vouched back along the book,
	-- `<<toll_charge cloth>>` the speaker (the reeve) holds the seller it names for the court.
	toll_sell = function(c, item: any): any
		return c:service("story.warrant", { act = "sell", item = if item ~= nil then text_of(item) else nil }, false)
	end,
	toll_fence = function(c, item: any): any
		return c:service(
			"story.warrant",
			{ act = "fence", who = c.owner and c.owner.name, item = if item ~= nil then text_of(item) else nil },
			false
		)
	end,
	toll_vouch = function(c): any
		return c:service("story.warrant", { act = "vouch", who = c.owner and c.owner.name }, false)
	end,
	toll_trace = function(c, item: any): any
		return c:service("story.warrant", { act = "trace", item = text_of(item), by = c.owner and c.owner.name }, false)
	end,
	toll_charge = function(c, item: any): any
		return c:service("story.warrant", { act = "charge", item = text_of(item), by = c.owner and c.owner.name }, false)
	end,
	-- Fish days (Round 61, fish.rs): `<<fish_sell>>` sells the player's fresh catches to the
	-- speaker (ok() false, why() "stale" or "none"), `<<fish_give_back>>` the fish the speaker
	-- saw taken goes back to them, `<<fish_amerce>>` the reeve amerces it instead,
	-- `<<fish_leave>>` leave of the speaker to fish their water for a week, `<<fish_rent>>` the
	-- player brings the speaker eels for their rent, `<<kiddle told>>` / `<<kiddle pulled>>` /
	-- `<<kiddle share>>` the kiddle told of, pulled out, or kept quiet about for a share.
	fish_sell = function(c): any
		return c:service("story.fish", { act = "sell", to = c.owner and c.owner.name }, false)
	end,
	fish_give_back = function(c): any
		return c:service("story.fish", { act = "give_back" }, false)
	end,
	fish_amerce = function(c): any
		return c:service("story.fish", { act = "amerce" }, false)
	end,
	fish_leave = function(c): any
		return c:service("story.fish", { act = "leave" }, false)
	end,
	fish_rent = function(c): any
		return c:service("story.fish", { act = "rent", payer = c.owner and c.owner.name }, false)
	end,
	kiddle = function(c, how: any): any
		return c:service("story.fish", { act = "kiddle", how = text_of(how) }, false)
	end,
	-- Bones at the inns' tables (Round 62, bones.rs): `<<bones_bring>>` the speaker (the taker)
	-- brings the player to their partner's table and stands a first stake, `<<bones_ask_dice>>`
	-- the player asks to see the speaker's dice (ok() false, why() "refused", from a cheat),
	-- `<<bones_seize>>` the speaker (the watch) takes the dice of whoever the player has cause
	-- against, tries them, and charges their owner if false, `<<bones_try>>` the speaker throws
	-- the dice the player took, `<<bones_charge>>` the speaker (the watch) charges their owner,
	-- `<<bones_promise>>` the player promises the speaker (the master) to keep off the bones.
	bones_bring = function(c): any
		return c:service("story.bones", { act = "bring", taker = c.owner and c.owner.name }, false)
	end,
	bones_ask_dice = function(c): any
		return c:service("story.bones", { act = "ask", who = c.owner and c.owner.name }, false)
	end,
	bones_seize = function(c, who: any): any
		local w = if who ~= nil then text_of(who) else text_of(story_info("bones", nil, "bones_cause_with"))
		return c:service("story.bones", { act = "seize", who = w, by = c.owner and c.owner.name }, false)
	end,
	bones_try = function(c, who: any): any
		local w = if who ~= nil then text_of(who) else text_of(story_info("bones", nil, "bones_held"))
		return c:service("story.bones", { act = "try", who = w, by = c.owner and c.owner.name }, false)
	end,
	bones_charge = function(c, who: any): any
		local w = if who ~= nil then text_of(who) else text_of(story_info("bones", nil, "bones_held"))
		return c:service("story.bones", { act = "charge", who = w }, false)
	end,
	bones_promise = function(c): any
		return c:service("story.bones", { act = "promise" }, false)
	end,
	-- The healer's hands and the beast (Round 63, sick.rs): `<<sick_look>>` the speaker (a
	-- healer) looks the player over, `<<sick_cure>>` mends for the price, `<<sick_half>>` half
	-- now and the rest in the healer's days, `<<sick_charity>>` for nothing (ok() false when
	-- they won't), `<<sick_settle>>` the rest paid; the one who saw: `<<sick_came>>` they had
	-- their word, `<<sick_silence>>` their silence bought, `<<sick_refuse>>` refused (they tell
	-- the reeve); `<<sick_claim>>` the beast's head claimed from the speaker (the reeve).
	sick_look = function(c): any
		return c:service("story.sick", { act = "look", healer = c.owner and c.owner.name }, false)
	end,
	sick_cure = function(c): any
		return c:service("story.sick", { act = "cure", healer = c.owner and c.owner.name }, false)
	end,
	sick_half = function(c): any
		return c:service("story.sick", { act = "half", healer = c.owner and c.owner.name }, false)
	end,
	sick_charity = function(c): any
		return c:service("story.sick", { act = "charity", healer = c.owner and c.owner.name }, false)
	end,
	sick_settle = function(c): any
		return c:service("story.sick", { act = "settle", healer = c.owner and c.owner.name }, false)
	end,
	sick_came = function(c): any
		return c:service("story.sick", { act = "came", who = c.owner and c.owner.name }, false)
	end,
	sick_silence = function(c): any
		return c:service("story.sick", { act = "silence", who = c.owner and c.owner.name }, false)
	end,
	sick_refuse = function(c): any
		return c:service("story.sick", { act = "refuse", who = c.owner and c.owner.name }, false)
	end,
	sick_claim = function(c): any
		return c:service("story.sick", { act = "claim" }, false)
	end,
	-- Wounds before the reeve, wear at the anvil (Round 64, wounds.rs): `<<wounds_look>>` the
	-- speaker (a healer) looks the player's wounds over, `<<wounds_bind>>` binds the bleeding,
	-- `<<wounds_close>>` closes every wound (`<<wounds_close scars>>` and the scars),
	-- `<<wounds_complain>>` the latest wound from a named hand taken to the reeve,
	-- `<<wounds_settle>>` what the court laid on the player paid; `<<anvil_look>>` the speaker
	-- (a smith) looks over the player's gear, `<<anvil_mend>>` the worst mended (`<<anvil_mend
	-- all>>` everything). ok() and why() as ever.
	wounds_look = function(c): any
		return c:service("story.wounds", { act = "look", healer = c.owner and c.owner.name }, false)
	end,
	wounds_bind = function(c): any
		return c:service("story.wounds", { act = "bind", healer = c.owner and c.owner.name }, false)
	end,
	wounds_close = function(c, what: any): any
		local scars = what ~= nil and text_of(what) == "scars"
		return c:service("story.wounds", { act = "close", healer = c.owner and c.owner.name, scars = scars }, false)
	end,
	wounds_complain = function(c): any
		return c:service("story.wounds", { act = "complain" }, false)
	end,
	wounds_settle = function(c): any
		return c:service("story.wounds", { act = "settle" }, false)
	end,
	anvil_look = function(c): any
		return c:service("story.wounds", { act = "anvil", smith = c.owner and c.owner.name }, false)
	end,
	anvil_mend = function(c, what: any): any
		local item = if what ~= nil then text_of(what) else ""
		return c:service("story.wounds", { act = "mend", smith = c.owner and c.owner.name, item = item }, false)
	end,
	-- Armed in the market (Round 65, arms.rs): `<<arms_leave_with>>` the player's arms left
	-- with the speaker (their host), `<<arms_take_back>>` taken back from them,
	-- `<<arms_redeem>>` the court's fine paid and the arms given back, `<<arms_licence>>` the
	-- reeve's leave to go armed today, `<<arms_pay_owed>>` what the view laid on them paid.
	arms_leave_with = function(c): any
		return c:service("story.arms", { act = "leave_with", host = c.owner and c.owner.name }, false)
	end,
	arms_take_back = function(c): any
		return c:service("story.arms", { act = "take_back", host = c.owner and c.owner.name }, false)
	end,
	arms_redeem = function(c): any
		return c:service("story.arms", { act = "redeem" }, false)
	end,
	arms_licence = function(c): any
		return c:service("story.arms", { act = "licence" }, false)
	end,
	arms_pay_owed = function(c): any
		return c:service("story.arms", { act = "pay_owed" }, false)
	end,
	-- Titles the Valley gives (Round 66, offices.rs): `<<office_answer serve>>` the player answers
	-- the homage (serve, excuse, refuse, stand_down), `<<offices_pay_owed>>` what the view laid on
	-- them paid; at a brewer, `<<ale_taste>>` the taster tastes their ale, `<<ale_verdict full>>`
	-- sets the price (full, half, none; `<<ale_verdict full bribe>>` for the gallon offered),
	-- `<<ale_note measure>>` a fault noted for the court (early, measure), `<<ale_let early>>` let go.
	office_answer = function(c, how: any): any
		return c:service("story.offices", { act = "answer", how = text_of(how), talk = true }, false)
	end,
	offices_pay_owed = function(c): any
		return c:service("story.offices", { act = "pay_owed" }, false)
	end,
	ale_taste = function(c): any
		return c:service("story.offices", { act = "taste", who = c.owner and c.owner.name }, false)
	end,
	ale_verdict = function(c, price: any, bribe: any): any
		local b = bribe ~= nil and text_of(bribe) == "bribe"
		return c:service(
			"story.offices",
			{ act = "verdict", who = c.owner and c.owner.name, price = text_of(price), bribe = b },
			false
		)
	end,
	ale_note = function(c, fault: any): any
		return c:service("story.offices", { act = "note", who = c.owner and c.owner.name, fault = text_of(fault) }, false)
	end,
	ale_let = function(c, fault: any): any
		return c:service("story.offices", { act = "let", who = c.owner and c.owner.name, fault = text_of(fault) }, false)
	end,
	-- After the bell (Round 67, curfew.rs): `<<curfew_sit>>` the taverner lets the player sit on
	-- after the curfew bell (ok() false and why() when not).
	curfew_sit = function(c): any
		return c:service("story.curfew", { act = "sit", who = c.owner and c.owner.name }, false)
	end,
	-- The lights on the barrow (Round 68, necromancer.rs): `<<necro_tell lights>>` the speaker
	-- tells the player a sign; `<<necro_warrant>>` the reeve's warrant and bounty;
	-- `<<necro_take>>` the digger taken in the reeve's name; `<<necro_share>>` half for
	-- silence; `<<necro_fight>>`; `<<necro_leave>>`; `<<necro_bounty>>` the reeve pays it;
	-- `<<necro_lay>>` the keeper lays the head again (ok() false and why() when not).
	necro_tell = function(c, key: any): any
		return c:service(
			"story.necromancer",
			{ act = "tell", key = text_of(key), who = c.owner and c.owner.name },
			false
		)
	end,
	necro_warrant = function(c): any
		return c:service("story.necromancer", { act = "warrant" }, false)
	end,
	necro_take = function(c): any
		return c:service("story.necromancer", { act = "take" }, false)
	end,
	necro_share = function(c): any
		return c:service("story.necromancer", { act = "share" }, false)
	end,
	necro_fight = function(c): any
		return c:service("story.necromancer", { act = "fight" }, false)
	end,
	necro_leave = function(c): any
		return c:service("story.necromancer", { act = "leave" }, false)
	end,
	necro_bounty = function(c): any
		return c:service("story.necromancer", { act = "bounty" }, false)
	end,
	necro_lay = function(c): any
		return c:service("story.necromancer", { act = "lay" }, false)
	end,
	-- The dead who walk (Round 69, revenant.rs): `<<rev_tell bed>>` the speaker tells the
	-- player a sign; `<<rev_watch>>` the keeper watches the grave with the player tonight;
	-- `<<rev_confess>>` the dead says its wrong; `<<rev_strike>>` struck at the grave;
	-- `<<rev_right>>` the reeve sets the wrong right; `<<rev_leave>>` the reeve gives the bold
	-- leave; `<<rev_lay_day>>` the keeper opens the grave at noon to lay the dead (ok() false
	-- and why() when not).
	rev_tell = function(c, key: any): any
		return c:service(
			"story.revenant",
			{ act = "tell", key = text_of(key), who = c.owner and c.owner.name },
			false
		)
	end,
	rev_watch = function(c): any
		return c:service("story.revenant", { act = "watch" }, false)
	end,
	rev_confess = function(c): any
		return c:service("story.revenant", { act = "confess" }, false)
	end,
	rev_strike = function(c): any
		return c:service("story.revenant", { act = "strike" }, false)
	end,
	rev_right = function(c): any
		return c:service("story.revenant", { act = "right" }, false)
	end,
	rev_leave = function(c): any
		return c:service("story.revenant", { act = "leave" }, false)
	end,
	rev_lay_day = function(c): any
		return c:service("story.revenant", { act = "lay_day" }, false)
	end,
	-- The constable's staff (Round 70, constable.rs): `<<con_answer serve>>` (serve, excuse,
	-- refuse); `<<con_set_watch>>` the speaker told they keep tonight's watch; `<<con_penny>>`
	-- the speaker asked for their penny for the stocks; `<<con_wright>>` the stocks paid for;
	-- `<<con_ask>>` the speaker asked about the hue; `<<con_word justly>>` (or unjustly);
	-- `<<con_present watch>>` a fault of that kind presented at the view; `<<con_done>>`
	-- nothing more to present (ok() false and why() when not).
	con_answer = function(c, how: any): any
		return c:service("story.constable", { act = "answer", how = text_of(how), by = "talk" }, false)
	end,
	con_set_watch = function(c): any
		return c:service("story.constable", { act = "set_watch", who = c.owner and c.owner.name }, false)
	end,
	con_penny = function(c): any
		return c:service("story.constable", { act = "penny", who = c.owner and c.owner.name }, false)
	end,
	con_wright = function(c): any
		return c:service("story.constable", { act = "wright" }, false)
	end,
	con_ask = function(c): any
		return c:service("story.constable", { act = "ask", who = c.owner and c.owner.name }, false)
	end,
	con_word = function(c, how: any): any
		return c:service("story.constable", { act = "word", how = text_of(how) }, false)
	end,
	con_present = function(c, kind: any): any
		return c:service("story.constable", { act = "present", kind = text_of(kind) }, false)
	end,
	con_done = function(c): any
		return c:service("story.constable", { act = "presents_done" }, false)
	end,
	-- The shrine ale (Round 71, shrine_ale.rs): `<<sa_ask>>` the speaker asked for malt or a
	-- penny; `<<sa_boughs>>` the boughs brought for the bower; `<<sa_quart>>` a quart bought;
	-- `<<sa_box>>` the speaker's pence in the King's box; `<<sa_hand all>>` (or short) the box
	-- handed in; `<<sa_game butts won>>` (or lost; ring); `<<sa_football stop>>` (or join).
	-- ok() false and why() when not.
	sa_ask = function(c): any
		return c:service("story.shrine_ale", { act = "ask", who = c.owner and c.owner.name }, false)
	end,
	sa_boughs = function(c): any
		return c:service("story.shrine_ale", { act = "boughs" }, false)
	end,
	sa_quart = function(c): any
		return c:service("story.shrine_ale", { act = "quart" }, false)
	end,
	sa_box = function(c): any
		return c:service("story.shrine_ale", { act = "box", who = c.owner and c.owner.name }, false)
	end,
	sa_hand = function(c, how: any): any
		return c:service("story.shrine_ale", { act = "hand", how = text_of(how) }, false)
	end,
	sa_game = function(c, which: any, how: any): any
		return c:service(
			"story.shrine_ale",
			{ act = "game", game = text_of(which), won = text_of(how) == "won" },
			false
		)
	end,
	sa_football = function(c, how: any): any
		return c:service("story.shrine_ale", { act = "football", how = text_of(how) }, false)
	end,
	-- Beating the bounds (Round 72, bounds.rs): `<<bd_ask>>` the player said they'd walk;
	-- `<<bd_bump take>>` (or pay, refuse) at the stone; `<<bd_set_stone tell>>` (or set) the
	-- crept stone set back; `<<bd_on_hedge down>>` (or leave, merrit); `<<bd_merrit pass>>`
	-- (or fail) at the hedge's maker; `<<bd_at_ford gospel pass>>` (or fail; eldest,
	-- constable; push pass or fail). ok() false and why() when not.
	bd_ask = function(c): any
		return c:service("story.bounds", { act = "ask" }, false)
	end,
	bd_bump = function(c, how: any): any
		return c:service("story.bounds", { act = "bump", how = text_of(how) }, false)
	end,
	bd_set_stone = function(c, how: any): any
		return c:service("story.bounds", { act = "stone", how = text_of(how) }, false)
	end,
	bd_on_hedge = function(c, how: any): any
		return c:service("story.bounds", { act = "hedge", how = text_of(how) }, false)
	end,
	bd_merrit = function(c, how: any): any
		return c:service("story.bounds", { act = "merrit", pass = text_of(how) == "pass" }, false)
	end,
	bd_at_ford = function(c, how: any, pass: any): any
		return c:service(
			"story.bounds",
			{ act = "ford", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	-- The harvest (Round 73, harvest.rs): `<<hv_ask>>` the player said they'd reap at the
	-- boon; `<<hv_on_meal custom>>` (or share, strike, back) over the short bread;
	-- `<<hv_on_tithe set pass>>` (or set fail; owed, constable, tell, blind) at the boughed
	-- sheaves; `<<hv_cut_neck you>>` (or eldest); `<<hv_on_glean glean>>` (or off, carry,
	-- leave). ok() false and why() when not.
	hv_ask = function(c): any
		return c:service("story.harvest", { act = "ask" }, false)
	end,
	hv_on_meal = function(c, how: any): any
		return c:service("story.harvest", { act = "meal", how = text_of(how) }, false)
	end,
	hv_on_tithe = function(c, how: any, pass: any): any
		return c:service(
			"story.harvest",
			{ act = "tithe", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	hv_cut_neck = function(c, how: any): any
		return c:service("story.harvest", { act = "neck", how = text_of(how) }, false)
	end,
	hv_on_glean = function(c, how: any): any
		return c:service("story.harvest", { act = "glean", how = text_of(how) }, false)
	end,
	-- Michaelmas (Round 74, michaelmas.rs): `<<mc_ask>>` the player said they'd keep the
	-- court; `<<mc_on_account tally>>` (or speak, vouch, quiet) at the reeve's roll;
	-- `<<mc_on_choose holder>>` (or poor pass, poor fail, struck, homage) at the choosing;
	-- `<<mc_on_lure statute>>` (or constable, sold) at the carter's bargain; `<<mc_on_ash you>>`
	-- (or corin, show pass, show fail, leave) for the gleaner nobody fastens. ok() false and
	-- why() when not.
	mc_ask = function(c): any
		return c:service("story.michaelmas", { act = "ask" }, false)
	end,
	mc_on_account = function(c, how: any): any
		return c:service("story.michaelmas", { act = "account", how = text_of(how) }, false)
	end,
	mc_on_choose = function(c, how: any, pass: any): any
		return c:service(
			"story.michaelmas",
			{ act = "choose", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	mc_on_lure = function(c, how: any): any
		return c:service("story.michaelmas", { act = "lure", how = text_of(how) }, false)
	end,
	mc_on_ash = function(c, how: any, pass: any): any
		return c:service(
			"story.michaelmas",
			{ act = "ash", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	-- Martinmas (Round 75, martinmas.rs): `<<mt_ask>>` the player said they'd keep the second
	-- tally; `<<mt_on_count true>>` (or let, bribed) at the wood gate; `<<mt_on_rings ring>>`
	-- (or pinfold, let) for the unringed pigs; `<<mt_on_distress pay>>` (or grace pass, grace
	-- fail, pig, leave) on rent day; `<<mt_on_share poor>>` (or debtor, reeve, keep) at the
	-- slaughter. ok() false and why() when not.
	mt_ask = function(c): any
		return c:service("story.martinmas", { act = "ask" }, false)
	end,
	mt_on_count = function(c, how: any): any
		return c:service("story.martinmas", { act = "count", how = text_of(how) }, false)
	end,
	mt_on_rings = function(c, how: any): any
		return c:service("story.martinmas", { act = "rings", how = text_of(how) }, false)
	end,
	mt_on_distress = function(c, how: any, pass: any): any
		return c:service(
			"story.martinmas",
			{ act = "distress", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	mt_on_share = function(c, how: any): any
		return c:service("story.martinmas", { act = "share", how = text_of(how) }, false)
	end,
	-- Christmas (Round 76, christmas.rs): `<<ch_ask>>` the player said they'd come to the lord's
	-- dinner; `<<ch_on_yule dead>>` (or gerda pass, gerda fail, green) at the chase;
	-- `<<ch_on_due pay>>` (or twelve pass, twelve fail, leave) for the rent given grace at
	-- Martinmas; `<<ch_on_cloth cloth>>` (or share, none) at the dinner. ok() false and why()
	-- when not.
	ch_ask = function(c): any
		return c:service("story.christmas", { act = "ask" }, false)
	end,
	ch_on_yule = function(c, how: any, pass: any): any
		return c:service(
			"story.christmas",
			{ act = "yule", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	ch_on_due = function(c, how: any, pass: any): any
		return c:service(
			"story.christmas",
			{ act = "due", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	ch_on_cloth = function(c, how: any): any
		return c:service("story.christmas", { act = "cloth", how = text_of(how) }, false)
	end,
	-- Candlemas (Round 77, candlemas.rs): `<<cm_ask>>` the player said they'd help put the
	-- meadow in defence; `<<cm_on_horse drive pass>>` (or drive fail, pound, leave) and
	-- `<<cm_on_ewe truss>>` (or verge pass, verge fail, pound) at the meadow; `<<cm_on_gap stop>>`
	-- (or present, leave) at the hedge; `<<cm_on_fold lantern>>` (or ewe, home) in the lambing
	-- fold; `<<cm_on_count vouch>>` (or word pass, word fail, leave) at the count. ok() false and
	-- why() when not.
	cm_ask = function(c): any
		return c:service("story.candlemas", { act = "ask" }, false)
	end,
	cm_on_horse = function(c, how: any, pass: any): any
		return c:service(
			"story.candlemas",
			{ act = "horse", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	cm_on_ewe = function(c, how: any, pass: any): any
		return c:service(
			"story.candlemas",
			{ act = "ewe", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	cm_on_gap = function(c, how: any): any
		return c:service("story.candlemas", { act = "gap", how = text_of(how) }, false)
	end,
	cm_on_fold = function(c, how: any): any
		return c:service("story.candlemas", { act = "fold", how = text_of(how) }, false)
	end,
	cm_on_count = function(c, how: any, pass: any): any
		return c:service(
			"story.candlemas",
			{ act = "count", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	-- Lady Day and Easter (Round 78, lady_day.rs): `<<ld_ask>>` the player said they'd help with
	-- the spring sowing; `<<ld_on_seed lend pass>>` (or lend fail, buy, tell, leave) at the
	-- sowing; `<<ld_on_harrow ask pass>>` (or ask fail, hire, hand) at the harrow;
	-- `<<ld_on_crows sling pass>>` (or sling fail, pay, leave) on the sown strips;
	-- `<<ld_on_eggs give>>` (or plead pass, plead fail, leave) at the Easter court. ok() false and
	-- why() when not.
	ld_ask = function(c): any
		return c:service("story.lady_day", { act = "ask" }, false)
	end,
	ld_on_seed = function(c, how: any, pass: any): any
		return c:service(
			"story.lady_day",
			{ act = "seed", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	ld_on_harrow = function(c, how: any, pass: any): any
		return c:service(
			"story.lady_day",
			{ act = "harrow", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	ld_on_crows = function(c, how: any, pass: any): any
		return c:service(
			"story.lady_day",
			{ act = "crows", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	ld_on_eggs = function(c, how: any, pass: any): any
		return c:service(
			"story.lady_day",
			{ act = "eggs", how = text_of(how), pass = text_of(pass) == "pass" },
			false
		)
	end,
	-- Homes (the RPG's G16): `<<buy_home old_paddock>>` buys it (rpg.buy_home; ok() false and
	-- why() when not).
	buy_home = function(c, home: any): any
		return c:service("rpg.buy_home", { home = text_of(home) }, false)
	end,
	-- `<<pay_wergild>>`: the wergild of a murder, paid to the slain's household (the speaker,
	-- if one of it; else the nearest of them, as at the watch's stop).
	pay_wergild = function(c): any
		return c:service("story.law", { act = "pay_wergild", kin = c.owner and c.owner.name }, false)
	end,
	-- `<<reward join thieves_guild>>`, `<<reward promote thieves_guild>>`, `<<reward xp 20>>`,
	-- `<<reward chits 10>>`, `<<reward item rope 2>>`, `<<reward standing "the Valley" 5>>`,
	-- `<<reward deed help "Mended the fence">>` (for the speaker), `<<reward pardon>>` (Round 48,
	-- standing.rs): paid as a quest's rewards are; ok() is false if a part wasn't paid.
	reward = function(c, kind: any, a: any, b: any): any
		local k = text_of(kind)
		local args: { [string]: any } = {}
		if k == "join" or k == "promote" then
			args[k] = text_of(a)
		elseif k == "pardon" then
			args.pardon = if a == nil then true else text_of(a)
		elseif k == "xp" or k == "chits" then
			args[k] = tonumber(a) or 0
		elseif k == "item" then
			args.items = { [text_of(a)] = tonumber(b) or 1 }
		elseif k == "standing" then
			args.standing = { [text_of(a)] = tonumber(b) or 0 }
		elseif k == "deed" then
			args.deed = { kind = text_of(a), text = if b ~= nil then text_of(b) else nil, to = c.owner and c.owner.name }
		else
			warn_log(`<<reward {k}>>: no such reward (xp, chits, item, deed, standing, join, promote, pardon)`)
			return nil
		end
		return c:service("story.reward", args, false)
	end,
	return_goods = function(c, how: any): any
		return c:service(
			"story.law",
			{ act = "return_goods", fence = c.owner and c.owner.name, reward = text_of(how) == "reward" },
			false
		)
	end,
	-- Stage directions (scenes.rs). `<<walk Kit "tavern.door">>`, `<<run Who Where>>`: by the
	-- NPC module when it takes the order, else a stand-in glide; with `wait`, the
	-- conversation waits until they are there.
	walk = function(c, who: any, where: any, how: string?): any
		return c:move_to(text_of(who), text_of(where), how, "walk")
	end,
	run = function(c, who: any, where: any, how: string?): any
		return c:move_to(text_of(who), text_of(where), how, "run")
	end,
	-- `<<face Kit player>>`: turns them to look at someone or somewhere.
	face = function(_, who: any, target: any): any
		direct("face", text_of(who), text_of(target))
		return nil
	end,
	-- `<<pose Kit slumped>>`: the animation module's pose (anim.pose), when it is there;
	-- `<<pose Kit slumped now>>` puts them straight into it, `<<pose Kit stand>>` lets go.
	pose = function(_, who: any, pose: any, now: any): any
		local how = direct("pose", text_of(who), text_of(pose), if text_of(now) == "now" then 1 else 0)
		if how == "none" then
			say(`  ({text_of(who)} would be {text_of(pose)}: anim.pose isn't in this game)`)
		elseif how ~= "anim" then
			warn_log(`<<pose {text_of(who)} {text_of(pose)}>>: {how}`)
		end
		return nil
	end,
	-- `<<die Kit>>`: they die (rpg.kill; else the story marks them dead). The scene goes on.
	die = function(c, who: any): any
		local name = text_of(who)
		c.killed = c.killed or {}
		c.killed[name] = true
		local how = direct("die", name)
		if how ~= "rpg" and how ~= "story" then
			warn_log(`<<die {name}>>: {how}`)
		end
		return nil
	end,
	-- `<<camera "Kit Fenn">>`: the conversation camera (anim.talk_camera) frames them and the
	-- player while they talk; `<<camera off>>` lets go (and so does the end of the scene).
	camera = function(c, who: any): any
		local name = text_of(who)
		local on = name ~= "" and string.lower(name) ~= "off"
		if direct("camera", if on then name else "off") == "anim" then
			c.camera_on = on
		end
		return nil
	end,
	-- `<<ignite "tavern.common" 5>>`: sets fire there (fire.ignite), radius in meters.
	ignite = function(_, where: any, radius: number?): any
		if direct("ignite", text_of(where), nil, tonumber(radius) or 4) == "none" then
			say(`  ({text_of(where)} would catch fire: fire.ignite isn't in this game)`)
		end
		return nil
	end,
	-- `<<wait_near player "tavern.cellar" 2>>`: holds until they are within that many meters
	-- (in the room, for a room's name).
	wait_near = function(c, who: any, where: any, meters: number?): any
		local a, b, m = text_of(who), text_of(where), tonumber(meters) or 2
		c:read_first()
		-- What it waits for, so a player played live (live.rs) goes there.
		c.near_of = { who = string.lower(a), where = b, m = m }
		c.dirty = true
		return function()
			local there = direct("near", a, b, m) == true
			if there then
				c.near_of = nil
				c.dirty = true
			end
			return there
		end
	end,
	-- `<<door "Coal store back door" open>>` (or shut, lock, unlock): the game's door
	-- (`game.door`, the RPG's), else a stand-in note.
	door = function(c, name: any, how: any?): any
		local n = text_of(name)
		local h = string.lower(if how ~= nil then text_of(how) else "open")
		c:read_first()
		local args: any = { name = n }
		if h == "open" then
			args.open = true
		elseif h == "shut" or h == "close" then
			args.open = false
		elseif h == "lock" then
			args.open, args.locked = false, true
		elseif h == "unlock" then
			args.locked = false
		else
			fail(`<<door>>: write open, shut, lock or unlock after the door's name, not '{h}'`)
		end
		if has_api("game.door") then
			local ok, err = pcall(call_api, "game.door", args)
			if not ok then
				warn_log(`<<door {n} {h}>>: {err}`)
			end
		else
			say(`  (the {n}: {h}; a stand-in, no game.door here)`)
		end
		return nil
	end,
	-- `<<wait_for cellar_open>>`: holds until that fact is set (true, or not 0 / "").
	wait_for = function(c, fact: any): any
		local k = fact_name(text_of(fact))
		c:read_first()
		return function()
			local v = F[k]
			return v ~= nil and v ~= false and v ~= 0 and v ~= ""
		end
	end,
	-- `<<wait_event room_on_fire "tavern.common" 6>>`: holds until a story event of that kind
	-- happened by, to or at them (`happened()`), or that many seconds passed (no limit
	-- without), so a scene still goes on in a game without the module that sends it.
	wait_event = function(c, kind: any, who: any, secs: number?): any
		local k, w, limit = text_of(kind), text_of(who), tonumber(secs)
		local waited = 0
		c:read_first()
		return function()
			waited += dt_now()
			return story_info("happened", k, w) == true or (limit ~= nil and waited >= limit)
		end
	end,
	-- `<<give wolf_pelt 2>>`: to the player. `<<take wolf_pelt 3>>`: from the player.
	give = function(c, item: string, count: number?): any
		return c:service("rpg.give", { item = text_of(item), count = tonumber(count) or 1 }, false)
	end,
	take = function(c, item: string, count: number?): any
		return c:service("rpg.take", { item = text_of(item), count = tonumber(count) or 1 }, false)
	end,
}

-- `<<walk>>` and `<<run>>`.
function Run:move_to(who: string, where: string, how: string?, kind: string): any
	local r = direct(kind, who, where)
	if r ~= "npc" and r ~= "glide" then
		warn_log(`<<{kind} {who} {where}>>: {r}`)
		return nil
	end
	if how == "wait" then
		return function()
			return direct("near", who, where, 1.2) == true
		end
	end
	return nil
end

-- The screens open now (their keys).
local function open_screens(): { string }
	local ok, st = pcall(call_api, "ui.screens", {})
	local out = {}
	if ok and type(st) == "table" then
		for _, s in st.open or {} do
			table.insert(out, s.key)
		end
	end
	return out
end

-- Calls a service API (`rpg.trade`...): ok() is whether it worked. With `screen`, the
-- conversation hides while the screen the service opened is up.
function Run:service(api_name: string, args: any, screen: boolean): any
	self.service_ok = false
	if not has_api(api_name) then
		warn_log(`<<{string.sub(api_name, 5)}>>: {api_name} isn't there (engine_rpg's); nothing happens`)
		return nil
	end
	local before = if screen then open_screens() else {}
	local ok, res = pcall(call_api, api_name, args)
	if not ok then
		warn_log(`{api_name}: {res}`)
		-- What stopped it, in words (an API's error says why not).
		self.service_why = string.gsub(tostring(res), "^.-:%d+: ", "")
		self.dirty = true
		return nil
	end
	self.service_ok = type(res) ~= "table" or res.ok ~= false
	self.service_why = if type(res) == "table" then res.why else nil
	self.dirty = true
	if not (screen and self.service_ok) then
		return nil
	end
	-- What opened: wait until it closes.
	local opened = {}
	for _, k in open_screens() do
		if not table.find(before, k) and k ~= "dialogue" then
			table.insert(opened, k)
		end
	end
	if #opened == 0 then
		return nil
	end
	self:hide()
	return function()
		local now = open_screens()
		for _, k in opened do
			if table.find(now, k) then
				return false
			end
		end
		return true
	end
end

-- The files `<<greet>>` and `<<topics>>` look in: this conversation's, then
-- dialogue/shared/'s.
function Run:talk_files(): { string }
	local out = { self.home or self.path }
	for _, f in story_info("files", "dialogue/shared") or {} do
		local name = string.gsub(f, "%.yarn$", "")
		if name ~= out[1] and not table.find(out, name) then
			table.insert(out, name)
		end
	end
	return out
end

-- Compiled files other than a conversation's own, by path (and name), kept while their
-- version holds.
local MODS: { [string]: any } = {}
local function module_cached(path: string): any
	local m = MODS[path]
	if m ~= nil and version_of(m.name) == m.ver then
		return m
	end
	local mod, ver, name = module_of(path)
	local by = {}
	for _, n in mod.nodes do
		local list = by[n.title]
		if list == nil then
			list = {}
			by[n.title] = list
		end
		table.insert(list, n)
	end
	m = { mod = mod, ver = ver, name = name, by = by }
	MODS[path] = m
	MODS[name] = m
	return m
end

-- Runs `f` with the conversation in another file (its nodes, its jumps), then back.
function Run:in_file(path: string, f: () -> any): any
	self:load()
	if self.home == nil then
		self.home = self.path
	end
	local m = module_cached(path)
	if m.name == self.path then
		return f()
	end
	local saved = { self.path, self.mod, self.ver, self.by }
	self.path, self.mod, self.ver, self.by = m.name, m.mod, m.ver, m.by
	local r = f()
	self.path, self.mod, self.ver, self.by = saved[1], saved[2], saved[3], saved[4]
	self.dirty = true
	return r
end

-- Runs this very node (not the best of its group), and where it jumps.
function Run:run_exact(n: any): any
	for _, key in n.once do
		once_seen(key, true)
	end
	self.node = n.title
	self.node_line = n.line
	table.insert(self.taken, n.title)
	if #self.taken > 64 then
		table.remove(self.taken, 1)
	end
	self.dirty = true
	local r = n.run(self, F)
	visit(n.title, true)
	visit(`@{self.path}:{n.line}`, true)
	while type(r) == "table" and r.jump ~= nil do
		r = self:run_node(r.jump)
	end
	return r
end

-- Whether all of a node's when: hold now.
function Run:fits(n: any): boolean
	for _, w in n.when do
		if not w(self, F) then
			return false
		end
	end
	return true
end

-- Every node in these files with this title (or a topic: header) that fits now:
-- { path, node, score }.
function Run:gather(files: { string }, title: string?): { any }
	local out = {}
	for _, path in files do
		self:in_file(path, function()
			for _, n in self.mod.nodes do
				local want = if title ~= nil then n.title == title else n.topic ~= nil
				if want and self:fits(n) then
					table.insert(out, { path = self.path, node = n, score = n.score })
				end
			end
			return nil
		end)
	end
	return out
end

-- `<<greet>>`.
function Run:greet()
	local list = self:gather(self:talk_files(), "Greeting")
	local best, best_score, best_seen = nil, -1, math.huge
	for _, g in list do
		local seen = visit(`@{g.path}:{g.node.line}`, false)
		if g.score > best_score or (g.score == best_score and seen < best_seen) then
			best, best_score, best_seen = g, g.score, seen
		end
	end
	if best ~= nil then
		local r = self:in_file(best.path, function()
			return self:run_exact(best.node)
		end)
		if r == STOP then
			self.goodbye = true
		end
	end
end

-- `<<topics>>`: the topic list until Goodbye (or a topic that stops the conversation).
function Run:topics_menu()
	while not self.goodbye do
		local list = self:gather(self:talk_files(), nil)
		local opts = self:options()
		local seen_text = {}
		local texts = {}
		for _, t in list do
			if not seen_text[t.node.topic] then
				seen_text[t.node.topic] = true
				table.insert(texts, t.node.topic)
				-- `topic: About {case_what()}`: its values filled in for the one talked to.
				local vals = nil
				if t.node.topic_vals ~= nil then
					local ok, v = pcall(t.node.topic_vals, self)
					vals = if ok then v else nil
				end
				local shown = tr(`{t.path}:{t.node.title}:topic`, t.node.topic, vals)
				opts:add(shown, true, nil, nil, t.node.line, function()
					return self:in_file(t.path, function()
						return self:run_exact(t.node)
					end)
				end)
			end
		end
		-- `dialogue.goodbye = "Farewell."` changes it. Read raw: the UI module's namespace
		-- raises on a name it doesn't have.
		local bye = rawget(D, "goodbye")
		opts:add(tr("story:goodbye", if type(bye) == "string" then bye else "Goodbye.", nil), true, nil, nil, 0, function()
			return STOP
		end)
		self.topics_now = if #texts > 0 then texts else nil
		self.dirty = true
		local r = opts:pick()
		self.topics_now = nil
		if r == STOP or r == nil and #opts.items == 0 then
			self.goodbye = true
		end
	end
	self.goodbye = nil
end

-- In story.walk, these commands run as in play (they only steer the conversation). Every
-- other is noted, not done: nothing happens in the world.
local WALK_RUNS = {
	spots = true,
	bonus = true,
	watch = true,
	barks = true,
	talk = true,
	greet = true,
	topics = true,
	hide = true,
}

-- A command met in story.walk: noted; `<<give>>` and `<<take>>` change the has_<item> facts
-- as the RPG's would, and services work (ok() is true).
function Run:walk_command(name: string, args: { any }): any
	local parts = {}
	for _, a in args do
		table.insert(parts, text_of(a))
	end
	table.insert(self.walking.effects, { command = name, args = parts, node = self.node })
	if (name == "give" or name == "take") and args[1] ~= nil then
		local key = `has_{text_of(args[1])}`
		local count = tonumber(args[2]) or 1
		local now = tonumber(F[key]) or 0
		F[key] = if name == "give" then now + count else math.max(0, now - count)
	end
	self.service_ok, self.service_why = true, nil
	return nil
end

-- `<<name args>>`: a built-in, one of dialogue.commands, or a method of the script that
-- started the conversation. A command that returns a function holds the conversation until
-- the function returns true.
function Run:command(name: string, args: { any }, n: number): any
	self.jumps = 0
	if self.walking and not WALK_RUNS[name] then
		return self:walk_command(name, args)
	end
	if name == "spots" then
		-- `<<spots 12 0.35>>`: the next options walked to have 12 s (then the #fallback),
		-- the world at 0.35 speed meanwhile. Nothing to read first: the lines stay up.
		self.spot_opts = { time = tonumber(args[1]), slow = tonumber(args[2]) }
		return nil
	elseif name == "bonus" then
		-- `<<bonus persuade 2 "You read the orders">>`: added to the next options' checks of
		-- that skill ("all" for every skill), with its reason shown.
		local skill, n = args[1], tonumber(args[2])
		if skill == nil or n == nil then
			fail(`<<bonus>>: write <<bonus persuade 2 "why">> (a skill or all, an amount, a reason)`)
		end
		self.bonuses = self.bonuses or {}
		table.insert(self.bonuses, {
			skill = text_of(skill),
			n = n,
			why = if args[3] ~= nil then text_of(args[3]) else "Bonus",
		})
		return nil
	elseif name == "watch" then
		-- `<<watch Soldier*>>`: they turn to follow the chooser through the next choice walked
		-- to, as the speaker does (`<<watch none>>`: nobody does).
		self.watch = self.watch or {}
		for _, a in args do
			table.insert(self.watch, text_of(a))
		end
		return nil
	elseif name == "barks" then
		-- `<<barks Murmur>>`: through the next choice walked to, node group Murmur is said as
		-- barks whenever the chooser steps into a spot or out of theirs, or time runs short.
		local title = text_of(args[1])
		self:load()
		if self.by[title] == nil then
			fail(`<<barks {title}>>: there is no node called '{title}' in {self.path}`)
		end
		self.barks_node = title
		return nil
	elseif name == "bark" then
		-- `<<bark Node>>`: said as barks once the lines before it are read; the conversation
		-- goes on at once.
		self:read_first()
		D.bark(self.path, text_of(args[1]), { owner = self.owner, chooser = self.opts.chooser })
		return nil
	end
	local f = Commands[name]
	if f == nil then
		local user = D.commands[name]
		if user ~= nil then
			f = function(_, ...)
				return user(...)
			end
		end
	end
	if f == nil then
		local s = self.owner and self.owner.script
		local m = s and s[name]
		if type(m) == "function" then
			f = function(_, ...)
				return m(s, ...)
			end
		end
	end
	if f == nil then
		fail(
			`<<{name}>>: no such command (a built-in, dialogue.commands.{name}, or a method of `
				.. "the script that started the conversation)"
		)
	end
	self:read_first()
	self.doing = name
	self.dirty = true
	local r = f(self, table.unpack(args))
	if type(r) == "function" then
		yield(PAUSE, "until", r)
	end
	self.doing = nil
	return nil
end

-- `<<wait 2>>`: the screen hidden for that many seconds of game time.
function Run:wait(seconds: any, n: number)
	self:read_first()
	self:hide()
	yield("wait", num(seconds))
end

function Run:main()
	if self.bark and self:pick_node(self.start, true) == nil then
		-- Nothing fits now: nothing is said (as a Valve query no rule matches).
		return
	end
	self:go(self.start)
	-- The last lines: the screen closes once the player reads past them.
	if self.ui and #self.buf > 0 then
		self:show(nil, false)
		yield(PAUSE, "closing")
	end
end

function Run:report()
	if not self.dirty then
		return
	end
	self.dirty = false
	local l = self.on_screen or self.last
	-- The field (`self.wait` is the <<wait>> command's method when there is none).
	local w = rawget(self, "wait")
	-- No dice (decided, not rolled): none rather than an empty table, which reads as a map.
	local roll = self.last_roll
	if roll and #roll.dice == 0 then
		roll = table.clone(roll)
		roll.dice = nil
	end
	report(self.id, {
		path = self.path,
		node = self.node or "",
		node_line = self.node_line or 0,
		speaker = l and l.speaker or "",
		text = l and l.text or "",
		options = if self.options_now and #self.options_now > 0 then self.options_now else nil,
		waiting = if self.done then "" elseif w == nil then "" else w.kind,
		taken = if #self.taken > 0 then self.taken else nil,
		lines = if #self.said > 0 then self.said else nil,
		done = self.done,
		error = self.error,
		bark = self.bark or nil,
		scene = self.scene or nil,
		earshot_of = self.earshot_of,
		near = if self.near_of and self.near_of.who == "player" then self.near_of.where else nil,
		near_m = if self.near_of then self.near_of.m else nil,
		start = self.start,
		ended_by = self.ended_by,
		checks = self.checks_now,
		shut = self.shut_now,
		roll = roll,
		owner = if self.owner then self.owner.name else nil,
		topics = self.topics_now,
	})
end

function Run:finish(err: string?)
	if self.done then
		return
	end
	self.done = true
	self.wait = nil
	self.options_now = nil
	if self.spots then
		spots_end(self.spots, nil)
		self.spots = nil
	end
	if err then
		self.error = err
		log_error(self.path, err)
	end
	self:hide()
	if self.camera_on then
		self.camera_on = false
		direct("camera", "off")
	end
	self.dirty = true
	self:report()
end

-- An error inside the conversation, with the .yarn line it happened at.
function Run:failed(e: any)
	local message = tostring(e)
	if not string.find(message, "%.yarn:%d+:") then
		for level = 0, 40 do
			local src, line = frame_info(self.co, level, "sl")
			if src == nil and level > 0 then
				break
			end
			src = string.gsub(src or "", "^[@=]", "")
			if string.sub(src, -5) == ".yarn" then
				message = `{src}:{line}: {message}`
				break
			end
		end
	end
	self:finish(message)
end

function Run:resume(...: any)
	local before = owner_now()
	set_owner(self.owner)
	local ok, a, b, c, d = resume(self.co, ...)
	set_owner(before)
	if not ok then
		self:failed(a)
		return
	end
	if status(self.co) == "dead" then
		self:finish(nil)
		return
	end
	if a == PAUSE then
		self.wait = { kind = b, n = c, check = c, choice = d }
	elseif a == "wait" then
		local secs = tonumber(b) or 0
		self.wait = { kind = "time", left = secs, total = secs }
	else
		-- task.synchronize and the like: on next frame.
		self.wait = { kind = "frame" }
	end
	self.dirty = true
end

-- What the screen shows now (nil once it closed).
local function screen_now(): any
	local ok, st = pcall(call_api, "dialogue.state", {})
	if ok then
		return st
	end
	return nil
end

function Run:follow(st: any)
	local i = st.node and tonumber(string.match(st.node, "^l(%d+)$"))
	local l = i and self.lines_shown and self.lines_shown[i]
	if l and l ~= self.on_screen then
		self.on_screen = l
		self.dirty = true
		-- Said as it shows on the conversation screen (once: a line shown again over options
		-- isn't said twice).
		self:speak(l, "conversation", 0)
	end
end

-- A scene's actor who died before the scene was done with them ends it: its node
-- `<Start>_Interrupted` is said instead when the file has one.
function Run:actor_died(): boolean
	for _, name in self.actors or {} do
		if not (self.killed and self.killed[name]) and story_info("dead", name) == true then
			self.ended_by = `{name} died`
			local title = `{self.start}_Interrupted`
			self:load()
			local o = table.clone(self.opts)
			o.actors = {}
			self:finish(nil)
			if self.by[title] ~= nil then
				D.scene(self.path, title, o)
			end
			return true
		end
	end
	return false
end

function Run:step(dt: number)
	if self.scene and self:actor_died() then
		return
	end
	local pick, stop, forced = take(self.id)
	if self.next_pick then
		pick, self.next_pick = self.next_pick, nil
		forced, self.next_forced = self.next_forced, nil
	end
	if pick ~= nil then
		self.forced = forced
	end
	if stop or self.stopping then
		self:finish(nil)
		return
	end
	local w = rawget(self, "wait")
	local arg = nil
	if w then
		local kind = w.kind
		if kind == "time" then
			w.left -= dt
			if w.left > 0 then
				return
			end
			arg = w.total - w.left
		elseif kind == "real" then
			-- Real seconds (a bark's line, a roll shown), whatever the world's speed.
			w.n -= real_dt()
			if w.n > 0 then
				return
			end
		elseif kind == "options" then
			if pick == nil and self.ui then
				local st = screen_now()
				if st == nil then
					-- Closed under it (another screen took its place): the conversation ends.
					self:finish(nil)
					return
				end
				self:follow(st)
				-- p<i>: option i (its check passed, if it has one); f<i>: its check failed.
				local k, i = string.match(st.node or "", "^([pf])(%d+)$")
				pick = tonumber(i)
				if pick ~= nil then
					self.screen_result = k == "p"
				end
			end
			if pick == nil then
				return
			end
			if pick < 1 or pick > w.n then
				warn_log(`{self.path}: there is no option {pick} (1 to {w.n})`)
				return
			end
			arg = pick
		elseif kind == "spots" then
			if pick == nil then
				local p, near, moments = spots_poll(w.choice)
				if near then
					for _, name in near do
						self:near_spot(w.choice, name)
					end
				end
				if moments then
					-- Of several at once (a step from one spot straight into another), the last.
					self:moment(moments[#moments])
				end
				if self.bark_next and (self.barking == nil or self.barking.done) then
					self:moment(self.bark_next)
				end
				pick = p
			end
			if pick == nil then
				return
			end
			if pick < 1 or pick > w.n then
				warn_log(`{self.path}: there is no option {pick} (1 to {w.n})`)
				return
			end
			arg = pick
		elseif kind == "reading" or kind == "closing" then
			if self.ui then
				local st = screen_now()
				if st ~= nil and st.node ~= "h" then
					self:follow(st)
					return
				end
			elseif pick == nil then
				-- Headless, a line at a time: waits for a pick (any) to go on.
				return
			end
		elseif kind == "until" or kind == "earshot" then
			local ok, done = pcall(w.check)
			if not ok then
				self:failed(done)
				return
			end
			if not done then
				return
			end
		end
	end
	self.wait = nil
	self.on_screen = nil
	self:resume(arg)
end

-- What `dialogue.start` returns.
local Handle = {}
local handle_methods: { [string]: any } = {}
Handle.__index = function(self: any, key: string): any
	local m = handle_methods[key]
	if m then
		return m
	end
	local c = rawget(self, "c")
	if key == "done" then
		return c.done
	elseif key == "node" then
		return c.node
	elseif key == "line" then
		local l = c.on_screen or c.last
		return l and l.text
	elseif key == "speaker" then
		local l = c.on_screen or c.last
		return l and l.speaker
	elseif key == "options" then
		return c.options_now and table.clone(c.options_now)
	elseif key == "waiting" then
		return if c.wait then c.wait.kind else nil
	elseif key == "error" then
		return c.error
	elseif key == "taken" then
		return table.clone(c.taken)
	elseif key == "path" then
		return c.path
	elseif key == "passed" then
		return c.passed == true
	elseif key == "roll" then
		return c.last_roll and table.clone(c.last_roll)
	end
	return nil
end
Handle.__tostring = function(self: any): string
	return `conversation {rawget(self, "c").path}`
end

-- Picks option `i` (1 is the first) when it shows options; `pass` (true or false) decides
-- its skill check instead of the dice.
function handle_methods.choose(self: any, i: number, pass: boolean?): any
	local c = rawget(self, "c")
	c.next_pick = i
	c.next_forced = pass
	return self
end

-- Ends it (the screen closes).
function handle_methods.stop(self: any)
	rawget(self, "c"):finish(nil)
end

-- Waits (in a task) until it ends; true unless it ended with an error.
function handle_methods.wait(self: any): boolean
	local c = rawget(self, "c")
	while not c.done do
		task.wait()
	end
	return c.error == nil
end

-- Starts the conversation at node `node` ("Start") of the .yarn file at `path`
-- ("dialogue/keeper"). Options: headless (lines to the log, picks by handle:choose or
-- story.choose, not the screen), step (headless, a line at a time: a pick goes on),
-- speakers ({ Keeper = { title, portrait, side } }), owner (the entity whose script runs its
-- commands; the calling script's), chooser (who walks to `#spot:` options, an entity or its
-- name; the player).
local function new_run(what: string, path: string, node: string?, opts: any?, bark: boolean, scene: boolean?): any
	local o = opts or {}
	if type(o.chooser) == "string" then
		local who = world.find(o.chooser)
		if who == nil then
			fail(`{what}: there is no entity '{o.chooser}' to be the chooser`)
		end
		o.chooser = who
	end
	local c = setmetatable({
		id = new_id(),
		path = path,
		start = node or "Start",
		opts = o,
		owner = if o.owner ~= nil then o.owner else owner_now(),
		ui = not bark and not o.headless and has_api("ui.show") and has_api("dialogue.state"),
		bark = bark,
		scene = scene == true,
		pace = tonumber(o.pace),
		buf = {},
		taken = {},
		jumps = 0,
		said = {},
		dirty = true,
		done = false,
	}, Run)
	c:load()
	if c.scene then
		-- Its actors: given, else its owner; one who dies ends the scene.
		local actors = {}
		for _, a in o.actors or {} do
			table.insert(actors, text_of(a))
		end
		if o.actors == nil and c.owner ~= nil then
			table.insert(actors, c.owner.name)
		end
		c.actors = actors
	end
	c.co = coroutine.create(function()
		c:main()
	end)
	table.insert(ORDER, c)
	-- The first lines show this frame.
	c:resume()
	c:report()
	return setmetatable({ id = c.id, c = c }, Handle)
end

function D.start(path: string, node: string?, opts: any?): any
	return new_run("dialogue.start", path, node, opts, false)
end

-- Says node `node` of `path` as barks: each line over its speaker's head (looked for among
-- the owner's children first, then everywhere) for a moment, one after another, while play
-- goes on. Of a node group, the one that fits best now; nil when none does. Options: owner
-- (whose script runs its commands; the calling script's), chooser (for standing_at()).
function D.bark(path: string, node: string, opts: any?): any
	local h = new_run("dialogue.bark", path, node, opts, true)
	if rawget(h, "c").done and #rawget(h, "c").said == 0 then
		return nil
	end
	return h
end

-- Plays node `node` of `path` as a scene: its lines said over the speakers' heads, one after
-- another, while the player walks about (no screen, no camera of its own); a line waits while
-- the player is out of earshot of its speaker (opts.earshot meters, 14; 0: never waits); its
-- options show on the conversation screen, or by walking to #spot:s; stage directions are
-- commands (<<walk>>, <<run>>, <<face>>, <<pose>>, <<die>>, <<ignite>>, <<wait_near>>,
-- <<wait_for>>). One of opts.actors (its owner, when not given) dying ends it, and node
-- `<node>_Interrupted` plays instead when there is one. opts.pace stretches every line's time.
function D.scene(path: string, node: string?, opts: any?): any
	return new_run("dialogue.scene", path, node, opts, false, true)
end

-- One way through a conversation, for story.walk (walk.rs): node `node` of `path` run with
-- nothing shown, said or done in the world (commands are noted; give and take change the
-- has_<item> facts), the player picking `picks` in turn ({i, pass}: the option, and how its
-- check goes). Returns the lines it reached ({path, line}: said, or options offered), the
-- commands it met, what was picked, and where it stopped: "end", "stop", "options" (with
-- the options open there: {text, check, red}) or "error".
function D.walk_once(path: string, node: string?, picks: any, opts: any?): any
	local o = opts or {}
	local w = { lines = {}, effects = {}, picked = {} }
	local c = setmetatable({
		id = 0,
		path = path,
		start = node or "Start",
		opts = o,
		owner = o.owner,
		ui = false,
		bark = false,
		scene = false,
		buf = {},
		taken = {},
		jumps = 0,
		said = {},
		dirty = false,
		done = false,
		walking = w,
	}, Run)
	local out: any = { lines = w.lines, effects = w.effects, picked = w.picked }
	local loaded, why = pcall(function()
		c:load()
	end)
	if not loaded then
		out.ended, out.error = "error", tostring(why)
		return out
	end
	-- The node asked for, even when its when: doesn't hold now (a topic, a greeting for a
	-- later stage): of a group, the one that fits, else the first.
	local picked, first = pcall(function()
		return c:pick_node(c.start, true)
	end)
	if not picked then
		first = nil
	end
	if first == nil then
		first = c.by[c.start] and c.by[c.start][1]
		out.when_ignored = first ~= nil
	end
	if first == nil then
		out.ended, out.error = "error", `there is no node called '{c.start}' in {path}`
		return out
	end
	local co = coroutine.create(function()
		return c:run_exact(first)
	end)
	local k, arg = 0, nil
	for _ = 1, 10000 do
		local before = owner_now()
		set_owner(c.owner)
		local fine, a, b = resume(co, arg)
		set_owner(before)
		arg = nil
		if not fine then
			out.ended, out.error, out.node = "error", tostring(a), c.node
			return out
		end
		if status(co) == "dead" then
			out.ended = if a == STOP then "stop" else "end"
			out.node = c.node
			return out
		end
		if a == PAUSE and b == "options" then
			k += 1
			local p = picks[k]
			local texts = c.options_now or {}
			if p == nil then
				local list = {}
				for i, t in texts do
					list[i] = { text = t }
				end
				for _, info in c.checks_now or {} do
					local it = list[info.option]
					if it then
						it.check, it.red = info.skill, info.red == true
					end
				end
				out.ended, out.options, out.node = "options", list, c.node
				return out
			end
			c.forced = p.pass
			table.insert(w.picked, texts[p.i] or `#{p.i}`)
			arg = p.i
		end
		-- Anything else (a wait, a held command) goes on at once.
	end
	out.ended, out.node = "too long", c.node
	return out
end

-- Whether a conversation is going on (barks aside).
function D.running(): boolean
	for _, c in ORDER do
		if not c.done and not c.bark then
			return true
		end
	end
	return false
end

-- ------------------------------------------------------------------------------ quests

quests = {}

-- Starts a quest (quests/<id>.quest) by hand; returns its state.
function quests.start(id: string): string
	return quest_ctl("start", id)
end

function quests.complete(id: string): string
	return quest_ctl("complete", id)
end

function quests.fail(id: string): string
	return quest_ctl("fail", id)
end

-- "inactive", "active", "completed" or "failed".
function quests.state(id: string): string
	return quest_ctl("state", id)
end

-- The stage it is in ("" when none: not started, or over).
function quests.stage(id: string): string
	return quest_ctl("stage", id)
end

-- Puts it in that stage by hand (testing, or a script that knows better).
function quests.set_stage(id: string, stage: string): string
	return quest_ctl("set_stage", id, stage)
end

local quest_conditions: any = nil
local quest_version = 0
local Q = setmetatable({}, { __index = Ops })

-- Each quest's conditions now: { start, fail, done = {...}, n = {...} } or { error }.
local function eval_quests(ids: { string }): any
	local m, v = quest_module(quest_version)
	if m ~= nil then
		quest_conditions = m
	end
	quest_version = v
	local out = {}
	if quest_conditions == nil then
		return out
	end
	for _, id in ids do
		local q = quest_conditions[id]
		if q then
			CURRENT_QUEST = id
			local ok, r = pcall(function()
				local r: any = { done = {}, n = {} }
				if q.start_when then
					r.start = not not q.start_when(Q, F)
				end
				if q.fail_when then
					r.fail = not not q.fail_when(Q, F)
				end
				for i, o in q.objectives do
					r.done[i] = if o.done then not not o.done(Q, F) else false
					r.n[i] = if o.n then (tonumber(o.n(Q, F)) or 0) else 0
				end
				-- Each stage's exits: whether its condition holds now.
				r.exits = {}
				for k, st in q.stages or {} do
					local e = {}
					for j, x in st do
						e[j] = if x.when then not not x.when(Q, F) else false
					end
					r.exits[k] = e
				end
				return r
			end)
			CURRENT_QUEST = nil
			out[id] = if ok then r else { error = tostring(r) }
		end
	end
	return out
end

-- A story event (story.rs's handle_event): for each quest id, whether its start_on holds
-- (`start`) and which of its objectives' `on` hold (`on`, one per objective).
function __quest_event(ev: any, ids: { string }): any
	local m, v = quest_module(quest_version)
	if m ~= nil then
		quest_conditions = m
	end
	quest_version = v
	local out = {}
	if quest_conditions == nil then
		return out
	end
	CURRENT_EVENT = ev
	for _, id in ids do
		local q = quest_conditions[id]
		if q then
			CURRENT_QUEST = id
			local ok, r = pcall(function()
				local r: any = { start = false, on = {} }
				if q.start_on then
					r.start = not not q.start_on(Q, F)
				end
				for i, o in q.objectives do
					r.on[i] = if o.on then not not o.on(Q, F) else false
				end
				return r
			end)
			CURRENT_QUEST = nil
			if ok then
				out[id] = r
			else
				warn_log(`quest {id}, event {ev.kind}: {r}`)
			end
		end
	end
	CURRENT_EVENT = nil
	return out
end

-- A story event from a script: `quests.event("craft", { item = "iron_sword" })`
-- (kind, then actor, target, place, item, amount and anything else).
function quests.event(kind: string, data: any?)
	local ev: any = { kind = kind }
	for k, val in data or {} do
		ev[k] = val
	end
	story_event(ev)
end

-- The story clock: game hours since the game began.
function quests.hours(): number
	return story_info("hours") :: number
end

-- What filled a role of a running quest (an entity's name, a place's id, a value).
function quests.role(id: string, role: string): string
	return quest_ctl("role", id, role)
end

-- Whether someone ("player": the player) is in a place (its room, or its radius).
function quests.at_place(name: string, place: string): boolean
	return Funcs.at_place(name, place)
end

-- Whether someone of that name died ("Bandit*": anyone whose name starts so).
function quests.dead(name: string): boolean
	return Funcs.dead(name)
end

-- Runs a console command ("setstage bounty hunt", "set gold 50", "help") and returns its
-- output.
function quests.console(command: string): string
	local r = call_api("story.console", { command = command })
	return r.output
end

-- Once a frame (story.rs's run_story): the conversations go on, the quests' conditions are
-- evaluated (only that with quests_only). Returns { quests = {...}, live = { ids of the
-- conversations going } }.
function __story_tick(ids: { string }, quests_only: boolean?): any
	if quests_only then
		return { quests = eval_quests(ids) }
	end
	local dt = dt_now()
	for _, c in table.clone(ORDER) do
		if not c.done then
			-- One conversation's error ends it, not every conversation's frame.
			local ok, err = pcall(c.step, c, dt)
			if not ok then
				c:failed(err)
			end
		end
		c:report()
	end
	local live = {}
	local keep = {}
	for _, c in ORDER do
		if not c.done then
			table.insert(keep, c)
			table.insert(live, c.id)
		end
	end
	ORDER = keep
	return { quests = eval_quests(ids), live = live }
end
