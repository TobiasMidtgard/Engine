--!strict
-- The innkeeper: only a figure. Talking is its Talk component's (tags innkeeper and gossip),
-- so it talks from the shared files (dialogue/shared/talk.yarn greets, services.yarn's topics
-- offer a room, rumours and the bounty) like anyone else with a Talk component and no file
-- of their own. It builds itself in `construct`, so the editor shows it before Play.
local Innkeeper = {}
Innkeeper.props = {}

local SHIRT = { base_color = { 0.42, 0.36, 0.28, 1 }, perceptual_roughness = 0.92 }
local APRON = { base_color = { 0.78, 0.74, 0.64, 1 }, perceptual_roughness = 0.95 }
local VEST = { base_color = { 0.2, 0.09, 0.06, 1 }, perceptual_roughness = 0.85 }
local SKIN = { base_color = { 0.62, 0.44, 0.34, 1 }, perceptual_roughness = 0.7 }
local HAIR = { base_color = { 0.08, 0.06, 0.05, 1 }, perceptual_roughness = 0.8 }
local PEWTER = { base_color = { 0.55, 0.56, 0.58, 1 }, metallic = 1, perceptual_roughness = 0.4 }

local function part(name: string, shape: any, at: Vec3, material: any, rotation: Quat?, scale: Vec3?): any
	return {
		name = name,
		components = {
			Transform = { translation = at, rotation = rotation or quat.identity, scale = scale or vec3.one },
			MeshRenderer = { mesh = { shape = shape }, material = { inline = material } },
		},
	}
end

-- A broad figure in an apron with a tankard, facing its +z.
function Innkeeper:construct()
	self.body = self.entity:spawn({
		name = "Body",
		components = { Transform = {} },
		children = {
			part("Legs", { Cylinder = { radius = 0.2, height = 0.86, segments = 24 } }, vec3(0, 0.43, 0), VEST, nil, vec3(1, 1, 0.8)),
			part("Torso", { Capsule = { radius = 0.27, height = 0.5, segments = 24 } }, vec3(0, 1.17, 0), SHIRT, nil, vec3(1, 1, 0.82)),
			part("Vest", { Capsule = { radius = 0.28, height = 0.32, segments = 24 } }, vec3(0, 1.24, -0.01), VEST, nil, vec3(1.02, 1, 0.8)),
			part("Apron", { Cuboid = { size = { 0.46, 0.78, 0.03 } } }, vec3(0, 0.78, 0.22), APRON),
			part("Apron tie", { Torus = { radius = 0.27, tube = 0.012, segments = 32 } }, vec3(0, 1.0, 0), APRON, nil, vec3(1, 1, 0.82)),
			part("Head", { Sphere = { radius = 0.13, segments = 24 } }, vec3(0, 1.64, 0.01), SKIN, nil, vec3(1, 1.12, 1)),
			part("Hair", { Sphere = { radius = 0.135, segments = 24 } }, vec3(0, 1.69, -0.025), HAIR, nil, vec3(1.02, 0.9, 1)),
			part("Beard", { Sphere = { radius = 0.09, segments = 16 } }, vec3(0, 1.55, 0.08), HAIR, nil, vec3(1.1, 1, 0.8)),
			part("Left arm", { Capsule = { radius = 0.075, height = 0.5, segments = 12 } }, vec3(-0.33, 1.1, 0.02), SHIRT, quat.euler(0, 0, -0.12)),
			part("Right arm", { Capsule = { radius = 0.075, height = 0.42, segments = 12 } }, vec3(0.31, 1.16, 0.16), SHIRT, quat.euler(-1.0, 0, 0.1)),
			part("Tankard", { Cylinder = { radius = 0.055, height = 0.14, segments = 16 } }, vec3(0.32, 1.1, 0.38), PEWTER),
		},
	})
end

function Innkeeper:start()
	self.t = math.random() * 6
end

-- Breathes, and now and then wipes the tankard.
function Innkeeper:update(dt: number)
	self.t += dt
	local s = 1 + 0.012 * math.sin(self.t * 1.7)
	if self.body then
		self.body.scale = vec3(s, 1, s)
	end
end

return Innkeeper
