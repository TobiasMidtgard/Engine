--!strict
-- A notice board: two posts, a little roof and the notices pinned to it. Reading it (E) is a
-- `use` story event, which starts one of the board's jobs (quests/wolf_bounty.quest and
-- quests/board_letter.quest are one pool, so they take turns). Nothing here knows about
-- quests: the quests' `start_on` listens for the event. It builds itself in `construct`.
local Board = {}
Board.props = {}

local WALNUT = { base_color = { 0.2, 0.13, 0.08, 1 }, perceptual_roughness = 0.8 }
local OAK = { base_color = { 0.42, 0.3, 0.19, 1 }, perceptual_roughness = 0.85 }
local PAPER = { base_color = { 0.86, 0.82, 0.7, 1 }, perceptual_roughness = 0.95 }
local WAX = { base_color = { 0.55, 0.06, 0.05, 1 }, perceptual_roughness = 0.5 }

local function part(name: string, shape: any, at: Vec3, material: any, rotation: Quat?): any
	return {
		name = name,
		components = {
			Transform = { translation = at, rotation = rotation or quat.identity },
			MeshRenderer = { mesh = { shape = shape }, material = { inline = material } },
		},
	}
end

-- Faces its +z.
function Board:construct()
	local children = {
		part("Post", { Cylinder = { radius = 0.06, height = 2.1, segments = 12 } }, vec3(-0.72, 1.05, 0), WALNUT),
		part("Post", { Cylinder = { radius = 0.06, height = 2.1, segments = 12 } }, vec3(0.72, 1.05, 0), WALNUT),
		part("Face", { Cuboid = { size = { 1.5, 0.95, 0.06 } } }, vec3(0, 1.5, 0), OAK),
		part("Roof", { Cuboid = { size = { 1.75, 0.05, 0.38 } } }, vec3(0, 2.08, 0.04), WALNUT, quat.euler(-0.35, 0, 0)),
	}
	for i, n in { { -0.42, 1.62, 0.34, 0.44, 0.05 }, { 0.02, 1.52, 0.3, 0.38, -0.04 }, { 0.43, 1.66, 0.32, 0.3, 0.08 }, { 0.3, 1.3, 0.26, 0.22, -0.1 } } do
		table.insert(children, part(`Notice {i}`, { Quad = { size = { n[3], n[4] } } }, vec3(n[1], n[2], 0.035), PAPER, quat.euler(0, 0, n[5])))
		table.insert(children, part(`Pin {i}`, { Sphere = { radius = 0.018, segments = 8 } }, vec3(n[1], n[2] + n[4] / 2 - 0.04, 0.045), WAX))
	end
	self.entity:spawn({ name = "Board", components = { Transform = {} }, children = children })
end

return Board
