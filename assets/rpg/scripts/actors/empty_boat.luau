--!strict
-- STAND-IN: the empty boat on the beach (The Boat on the Lake brings it in). Searched, it
-- has a letter under its seat.
local Boat = {}

function Boat:on_interact(by)
	if facts.boat_searched then
		return
	end
	facts.boat_searched = true
	pcall(api, "rpg.give", { item = "boat_letter", count = 1 })
	print("Under the seat, wrapped in oilcloth: a letter that was never sent.")
end

return Boat
