--!strict
-- STAND-IN until NPC AI has a rat that smells cheese: what "Cheese barrel" does while A Rat
-- in the Cellar is at its cellar stage. Used with a wedge of cheese in hand, the cheese goes
-- in; a little later the rat goes in after it, and the lid goes on.
local Barrel = {}
Barrel.props = {
	wait = 6, -- seconds before the rat goes for the cheese @range 1 60 @unit s
}

function Barrel:start()
	self.t = 0
end

function Barrel:on_interact(by)
	if quests.stage("a_rat_in_the_cellar") ~= "cellar" or facts.cheese_in_barrel then
		return
	end
	if (tonumber(facts.has_cheese_wedge) or 0) <= 0 then
		print("An empty barrel. It wants something to bait it with.")
		return
	end
	pcall(api, "rpg.take", { item = "cheese_wedge", count = 1 })
	facts.cheese_in_barrel = true
	self.t = 0
end

function Barrel:update(dt: number)
	if not facts.cheese_in_barrel or facts.rat_in_barrel then
		return
	end
	self.t += dt
	if self.t >= self.props.wait then
		facts.rat_in_barrel = true
	end
end

return Barrel
