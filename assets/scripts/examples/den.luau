--!strict
-- A wolf den's look: a ring of stakes round straw (the kennel yard) or a stone well. The den is
-- a place in places/*.places (its `at` names this entity), so a quest's role can pick it, and
-- kills at it count for the bounty sent there. It builds itself in `construct`.
local Den = {}
Den.props = {
	look = "kennel", -- "kennel" or "well"
}

local WOOD = { base_color = { 0.2, 0.13, 0.08, 1 }, perceptual_roughness = 0.85 }
local STRAW = { base_color = { 0.62, 0.5, 0.26, 1 }, perceptual_roughness = 1 }
local STONE = { base_color = { 0.42, 0.41, 0.39, 1 }, perceptual_roughness = 0.9 }
local WATER = { base_color = { 0.01, 0.02, 0.03, 1 }, perceptual_roughness = 0.05 }

local function part(name: string, shape: any, at: Vec3, material: any, rotation: Quat?): any
	return {
		name = name,
		components = {
			Transform = { translation = at, rotation = rotation or quat.identity },
			MeshRenderer = { mesh = { shape = shape }, material = { inline = material } },
		},
	}
end

function Den:construct()
	local children = {}
	if self.props.look == "well" then
		table.insert(children, part("Wall", { Cylinder = { radius = 0.92, height = 0.55, segments = 32 } }, vec3(0, 0.275, 0), STONE))
		table.insert(children, part("Lip", { Torus = { radius = 0.8, tube = 0.16, segments = 32 } }, vec3(0, 0.56, 0), STONE))
		table.insert(children, part("Water", { Cylinder = { radius = 0.66, height = 0.02, segments = 32 } }, vec3(0, 0.5, 0), WATER))
		for _, x in { -0.9, 0.9 } do
			table.insert(children, part("Post", { Cylinder = { radius = 0.06, height = 1.5, segments = 8 } }, vec3(x, 1.05, 0), WOOD))
		end
		table.insert(children, part("Beam", { Cylinder = { radius = 0.05, height = 2.0, segments = 8 } }, vec3(0, 1.76, 0), WOOD, quat.euler(0, 0, math.pi / 2)))
		table.insert(children, part("Bucket", { Cylinder = { radius = 0.13, height = 0.22, segments = 16 } }, vec3(0.25, 1.2, 0), WOOD))
	else
		table.insert(children, part("Straw", { Cylinder = { radius = 2.4, height = 0.04, segments = 40 } }, vec3(0, 0.02, 0), STRAW))
		for k = 0, 13 do
			if k ~= 3 and k ~= 4 then -- the way in
				local a = k / 14 * math.pi * 2
				table.insert(children, part("Stake", { Cylinder = { radius = 0.06, height = 1.0, segments = 8 } }, vec3(math.cos(a) * 2.7, 0.5, math.sin(a) * 2.7), WOOD, quat.euler(0, 0, 0.06 * math.sin(k))))
			end
		end
		table.insert(children, part("Rail", { Torus = { radius = 2.7, tube = 0.035, segments = 48 } }, vec3(0, 0.82, 0), WOOD))
	end
	self.entity:spawn({ name = "Look", components = { Transform = {} }, children = children })
end

return Den
