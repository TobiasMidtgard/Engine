--!strict
-- STAND-IN until the mill's wheel is a machine: what "Wheel beam" does once The Bell Road
-- reaches the Burnt Mill. Used, it jams the waterwheel and the mill race floods the cellar.
local Beam = {}

function Beam:on_interact(by)
	local stage = quests.stage("the_bell_road")
	if stage ~= "bandits" and stage ~= "catch_up" then
		return
	end
	facts.wheel_jammed = true
	print("The beam goes into the spokes. The wheel groans and stops; water comes over the race.")
end

return Beam
