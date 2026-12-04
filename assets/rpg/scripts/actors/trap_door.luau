--!strict
-- STAND-IN until the innkeeper's cat is someone NPC AI moves: what "Cellar trap door" does
-- while A Rat in the Cellar is at its cellar stage. Left open, the cat comes down a little
-- later and the rat is gone.
local Trap = {}
Trap.props = {
	wait = 12, -- seconds before the cat has the rat @range 1 120 @unit s
}

function Trap:start()
	self.t = 0
end

function Trap:on_interact(by)
	if quests.stage("a_rat_in_the_cellar") ~= "cellar" then
		return
	end
	facts.trap_door_open = not facts.trap_door_open
	self.t = 0
end

function Trap:update(dt: number)
	if not facts.trap_door_open or facts.cat_caught_rat or quests.stage("a_rat_in_the_cellar") ~= "cellar" then
		return
	end
	self.t += dt
	if self.t >= self.props.wait then
		facts.cat_caught_rat = true
		print("Something yowls in the dark under the stairs. Then it is quiet.")
	end
end

return Trap
