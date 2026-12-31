-- Places are in metres on DCS's axes: x north, y up, z east.

local MODE_MAN, MODE_PT = 3, 4
local SOURCE_WAYPOINT, SOURCE_FLIR = 1, 2
local AZ_LIMIT, EL_DOWN, EL_UP = 110, -80, 25
local TURRET_RATE, SLEW_FIELDS_PER_S = 60, 0.5
local STICK_DEAD_ZONE = 0.15

local LONGEST_LOOK_M = 60000
local HIGHEST_GROUND_M = 9000
local SKY_M = 1000000
local SKY_RETRY_S = 1

local GetHeight = require("terrain").GetHeight

local handles = {}
local function handle(name)
    handles[name] = handles[name] or get_param_handle(name)
    return handles[name]
end

local function get(name)
    return handle(name):get() or 0
end

local function set(name, value)
    handle(name):set(value)
end

local function get3(name)
    return { get(name .. "_X"), get(name .. "_Y"), get(name .. "_Z") }
end

local function clamp(value, low, high)
    return math.max(low, math.min(high, value))
end

local function dot(a, b)
    return a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
end

local function along(from, way, distance)
    return { from[1] + way[1] * distance, from[2] + way[2] * distance, from[3] + way[3] * distance }
end

local function above_ground(place)
    return place[2] - (GetHeight(place[1], place[3]) or 0)
end

local function find_ground(from, way)
    local near, height = 0, above_ground(from)
    if height <= 0 then
        return nil
    end
    while near < LONGEST_LOOK_M do
        local far = near + math.max(10, near * 0.03, height * 0.25)
        local place = along(from, way, far)
        if place[2] > HIGHEST_GROUND_M and way[2] >= 0 then
            return nil
        end
        height = above_ground(place)
        if height <= 0 then
            for _ = 1, 16 do
                local middle = (near + far) / 2
                if above_ground(along(from, way, middle)) > 0 then
                    near = middle
                else
                    far = middle
                end
            end
            return along(from, way, far)
        end
        near = far
    end
    return nil
end

local function way_of(camera, az, el)
    az, el = math.rad(az), math.rad(el)
    local ahead, right, above = math.cos(el) * math.cos(az), math.cos(el) * math.sin(az), math.sin(el)
    local way = {}
    for i = 1, 3 do
        way[i] = ahead * camera.ahead[i] + right * camera.right[i] + above * camera.above[i]
    end
    return way
end

local function angles_to(camera, place)
    local way = along(place, camera.at, -1)
    local ahead, right, above = dot(way, camera.ahead), dot(way, camera.right), dot(way, camera.above)
    return math.deg(math.atan2(right, ahead)), math.deg(math.atan2(above, math.sqrt(ahead * ahead + right * right)))
end

local function read_camera()
    return {
        at = get3("OSPREYFLIR_AT"),
        ahead = get3("OSPREYFLIR_AHEAD"),
        above = get3("OSPREYFLIR_ABOVE"),
        right = get3("OSPREYFLIR_RIGHT"),
        az = get("OSPREYFLIR_VIEW_AZ"),
        el = get("OSPREYFLIR_VIEW_EL"),
    }
end

-- The mod doesn't publish the slew axes, but it offers every command it gets to this function, which
-- is there for logging.
local stick = { x = 0, y = 0 }
local function watch_stick()
    local commands = {}
    for _, control in ipairs(OSPREY_FLIR_CONTROLS or {}) do
        if control.name == "FLIR_SLEW_X" then
            commands[control.axis_command] = { "x", 1 }
        elseif control.name == "FLIR_SLEW_Y" then
            commands[control.axis_command] = { "y", -1 }
        end
    end
    local original = osprey_input_log
    osprey_input_log = function(device, command, value, ...)
        local axis = commands[command]
        if axis and type(value) == "number" then
            local size = clamp((math.abs(value) - STICK_DEAD_ZONE) / (1 - STICK_DEAD_ZONE), 0, 1)
            stick[axis[1]] = axis[2] * (value < 0 and -1 or 1) * size * size
        end
        if original then
            return original(device, command, value, ...)
        end
    end
end

-- While a spot is held, the mod's angle can reach its stop before the view does: then it's worked out
-- from the switches.
local function slewed(now, before, low, high, wanted, longest)
    local moved = now - before
    if moved ~= 0 then
        -- Anything faster is the turret starting up.
        return math.abs(moved) <= longest * 1.5 and moved or 0
    end
    if (now >= high and wanted > 0) or (now <= low and wanted < 0) then
        return clamp(wanted, -1, 1) * longest
    end
    return 0
end

local held, retry_s = nil, 0
local mods, mods_before = nil, nil

local function look_along(camera, way)
    local ground = find_ground(camera.at, way)
    retry_s = SKY_RETRY_S
    held = { place = ground or along(camera.at, way, SKY_M), sky = not ground and way or nil }
end

local function hold(camera, man, dt)
    if not held then
        look_along(camera, way_of(camera, camera.az, camera.el))
        return
    end
    if man then
        local longest = math.min(TURRET_RATE, get("OSPREY_FLIR_FOV_DEG") * SLEW_FIELDS_PER_S) * dt
        local x = get("OSPREY_FLIR_SLEW_RIGHT") - get("OSPREY_FLIR_SLEW_LEFT") + stick.x
        local y = get("OSPREY_FLIR_SLEW_UP") - get("OSPREY_FLIR_SLEW_DOWN") + stick.y
        local right = slewed(mods.az, mods_before.az, -AZ_LIMIT, AZ_LIMIT, x, longest)
        local up = slewed(mods.el, mods_before.el, EL_DOWN, EL_UP, y, longest)
        if right ~= 0 or up ~= 0 then
            local az, el = angles_to(camera, held.place)
            if math.abs(az) > AZ_LIMIT or el < EL_DOWN or el > EL_UP then
                az, el = camera.az, camera.el
            end
            az, el = clamp(az + right, -AZ_LIMIT, AZ_LIMIT), clamp(el + up, EL_DOWN, EL_UP)
            look_along(camera, way_of(camera, az, el))
            return
        end
    end
    if held.sky then
        retry_s = retry_s - dt
        if retry_s <= 0 then
            look_along(camera, held.sky)
        else
            held.place = along(camera.at, held.sky, SKY_M)
        end
    end
end

local function waypoint()
    if get("NAV_VALID") > 0.5 and get("MFD_LF_NC_W_ON") > 0.5 then
        local x, z = get("MFD_LF_NC_W_X"), get("MFD_LF_NC_W_Z")
        return { x, GetHeight(x, z) or 0, z }
    end
end

local function show_number(readout, value)
    local cells = MFD_READOUT and mfd_digit_param and MFD_READOUT[readout]
    if cells then
        local digits = string.format("%" .. cells .. "d", math.floor(math.abs(value) + 0.5))
        for cell = 1, cells do
            set(mfd_digit_param(readout, cell), tonumber(digits:sub(cell, cell)) or -1)
        end
    end
end

local function show_view(az, el)
    set("OSPREY_FLIR_AZ_DEG", az)
    set("OSPREY_FLIR_EL_DEG", el)
    set("OSPREY_FLIR_X", az * 3) -- the page's pixels per degree
    set("OSPREY_FLIR_Y", el * 3)
    set("OSPREY_FLIR_AZ_SIDE", az < 0 and 1 or 2)
    set("OSPREY_FLIR_EL_SIDE", el < 0 and 2 or 1)
    show_number("FLIR_AZ", az)
    show_number("FLIR_EL", el)
    if set_aircraft_draw_argument_value then
        set_aircraft_draw_argument_value(340, az / 180)
        set_aircraft_draw_argument_value(341, el / 90)
    end
end

local function step(dt)
    mods_before, mods = mods, { az = get("OSPREY_FLIR_AZ_DEG"), el = get("OSPREY_FLIR_EL_DEG") }
    local mode, source = get("OSPREY_FLIR_MODE"), get("OSPREY_FLIR_TARGET")
    local man = mode == MODE_MAN
    local camera = get("OSPREYFLIR_VIEW_ON") == 1 and read_camera() or nil

    local spot = nil
    if man or (mode == MODE_PT and source == SOURCE_FLIR) then
        if camera then
            hold(camera, man, dt)
        end
        spot = held and held.place
    else
        held = nil
        if mode == MODE_PT and source == SOURCE_WAYPOINT then
            spot = waypoint()
        end
    end

    if spot then
        set("OSPREYFLIR_SPOT_X", spot[1])
        set("OSPREYFLIR_SPOT_Y", spot[2])
        set("OSPREYFLIR_SPOT_Z", spot[3])
    end
    set("OSPREYFLIR_SPOT_ON", spot and 1 or 0)
    set("OSPREYFLIR_TURRET_AZ", mods.az)
    set("OSPREYFLIR_TURRET_EL", mods.el)
    set("OSPREYFLIR_TURRET_ON", 1)
    if camera then
        show_view(camera.az, camera.el)
    end
end

watch_stick()
return step
