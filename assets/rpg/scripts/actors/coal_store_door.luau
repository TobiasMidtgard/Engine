--!strict
-- STAND-IN until the cellar has its own: what "Coal store door" does while A Rat in the
-- Cellar is at its cellar stage (the quest puts this script on the door). Used while the rat
-- is in the coal store, it shuts the rat in.
local Door = {}

function Door:on_interact(by)
	if quests.stage("a_rat_in_the_cellar") ~= "cellar" then
		return
	end
	if quests.at_place("Cellar rat", "tavern.coal_store") then
		facts.rat_shut_in = true
		print("Shut in the coal store with the coal.")
	end
end

return Door
