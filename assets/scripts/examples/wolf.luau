--!strict
-- A wolf of a den (a place in places/courtyard.places): press Strike and it falls, and a `kill`
-- story event says where (its den), which the bounty quest (quests/wolf_bounty.quest) counts.
-- A day after it fell it is back on its feet, for the next bounty. It builds itself in
-- `construct`, so the editor shows it before Play.
local Wolf = {}
Wolf.props = {
	den = "", -- the place it belongs to
	coat = 0.5, -- grey (0) to tawny (1) @range 0 1
	respawn_hours = 24, -- game hours until it is back
}

local function part(name: string, shape: any, at: Vec3, material: any, rotation: Quat?, scale: Vec3?): any
	return {
		name = name,
		components = {
			Transform = { translation = at, rotation = rotation or quat.identity, scale = scale or vec3.one },
			MeshRenderer = { mesh = { shape = shape }, material = { inline = material } },
		},
	}
end

-- Four legs, a deep chest, a long head with ears, and a tail; it faces its +z.
function Wolf:construct()
	local c = self.props.coat
	local FUR = { base_color = { 0.3 + 0.12 * c, 0.29 + 0.04 * c, 0.27 - 0.06 * c, 1 }, perceptual_roughness = 0.95 }
	local DARK = { base_color = { 0.07, 0.065, 0.06, 1 }, perceptual_roughness = 0.9 }
	local EYE = { base_color = { 0, 0, 0, 1 }, emissive = { 1, 0.75, 0.25 }, emissive_strength = 3 }
	local legs = {}
	for i, at in { vec3(-0.12, 0.25, 0.3), vec3(0.12, 0.25, 0.3), vec3(-0.12, 0.25, -0.3), vec3(0.12, 0.25, -0.3) } do
		table.insert(legs, part(`Leg {i}`, { Capsule = { radius = 0.045, height = 0.42, segments = 10 } }, at, FUR))
	end
	self.body = self.entity:spawn({
		name = "Body",
		components = { Transform = {} },
		children = {
			legs[1],
			legs[2],
			legs[3],
			legs[4],
			part("Chest", { Capsule = { radius = 0.17, height = 0.6, segments = 20 } }, vec3(0, 0.58, 0.02), FUR, quat.euler(math.pi / 2, 0, 0), vec3(0.95, 1, 1.1)),
			part("Ruff", { Sphere = { radius = 0.2, segments = 20 } }, vec3(0, 0.66, 0.3), FUR, nil, vec3(0.95, 1, 0.9)),
			part("Head", { Sphere = { radius = 0.13, segments = 20 } }, vec3(0, 0.78, 0.5), FUR, nil, vec3(0.9, 0.9, 1.1)),
			part("Snout", { Cone = { radius = 0.07, height = 0.2, segments = 16 } }, vec3(0, 0.74, 0.66), FUR, quat.euler(math.pi / 2, 0, 0)),
			part("Nose", { Sphere = { radius = 0.025, segments = 8 } }, vec3(0, 0.745, 0.76), DARK),
			part("Ear", { Cone = { radius = 0.045, height = 0.11, segments = 8 } }, vec3(-0.07, 0.9, 0.46), DARK),
			part("Ear", { Cone = { radius = 0.045, height = 0.11, segments = 8 } }, vec3(0.07, 0.9, 0.46), DARK),
			part("Eye", { Sphere = { radius = 0.014, segments = 8 } }, vec3(-0.055, 0.8, 0.6), EYE),
			part("Eye", { Sphere = { radius = 0.014, segments = 8 } }, vec3(0.055, 0.8, 0.6), EYE),
			part("Tail", { Capsule = { radius = 0.05, height = 0.34, segments = 10 } }, vec3(0, 0.55, -0.42), FUR, quat.euler(-0.9, 0, 0)),
		},
	})
end

function Wolf:start()
	self.t = math.random() * 10
	self.fell_at = nil :: number?
	self.lying = 0 -- 0 standing, 1 on its side
end

function Wolf:update(dt: number)
	self.t += dt
	if self.fell_at ~= nil then
		self.lying = math.min(1, self.lying + dt * 2.5)
		if quests.hours() - self.fell_at >= self.props.respawn_hours then
			self.fell_at = nil
			self.entity:set("Interactable", { verb = "Strike", reach_m = 2.2 })
		end
	else
		self.lying = math.max(0, self.lying - dt)
	end
	if self.body then
		-- Breathing, and the head turning to look about, unless it lies on its side.
		local look = 0.35 * math.sin(self.t * 0.4) * (1 - self.lying)
		self.body.rotation = quat.euler(0, look, self.lying * 1.45)
		self.body.position = vec3(0, -0.12 * self.lying, 0)
	end
end

function Wolf:on_interact(by)
	if self.fell_at ~= nil then
		return
	end
	self.fell_at = quests.hours()
	self.entity:remove("Interactable")
	quests.event("kill", { target = self.entity.name, actor = if by then by.name else nil, place = self.props.den })
end

return Wolf
