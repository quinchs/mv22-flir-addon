-- The mod runs this file in several places, so nothing may happen here except returning the table.

if OSPREY_FLIR_PORT_VERSION ~= nil and OSPREY_FLIR_PORT_VERSION ~= 1 then
    return nil
end

local SETTINGS = {
    turret_forward_m = "OSPREYFLIR_FORWARD_M",
    turret_down_m = "OSPREYFLIR_DOWN_M",
    turret_right_m = "OSPREYFLIR_RIGHT_M",
    gain = "OSPREYFLIR_GAIN",
    level = "OSPREYFLIR_LEVEL",
    sharpness = "OSPREYFLIR_SHARPNESS",
}
-- Outside every setting's range, so the DLL uses its default. An unset parameter can read as 0.
local USE_DEFAULT = -1000000

local function warn(text)
    log.write("OspreyFlir", log.WARNING, text)
end

local function send_config()
    local ran, config = pcall(dofile, LockOn_Options.script_path .. "FlirPort/flir_config.lua")
    if not ran or type(config) ~= "table" then
        warn("flir_config.lua: not used, default settings instead: " .. (ran and "it returns no table" or tostring(config)))
        return
    end
    for setting, name in pairs(SETTINGS) do
        local value = config[setting]
        if type(value) ~= "number" then
            warn("flir_config.lua: " .. setting .. " isn't a number, default used")
            value = USE_DEFAULT
        end
        get_param_handle(name):set(value)
    end
    get_param_handle("OSPREYFLIR_CONFIGURED"):set(1)
end

local hold_step = nil

local function hold_spot(dt)
    if hold_step == false then
        return
    end
    local ran, why = pcall(function()
        hold_step = hold_step or dofile(LockOn_Options.script_path .. "FlirPort/flir_hold.lua")
        hold_step(dt)
    end)
    if not ran then
        hold_step = false
        warn("MAN and PT don't hold a spot: " .. tostring(why))
        get_param_handle("OSPREYFLIR_SPOT_ON"):set(0)
        get_param_handle("OSPREYFLIR_TURRET_ON"):set(0)
    end
end

local sent = false

return {
    version = 1,
    -- Target 6's texture. DCS counts these from 0.
    picture_material = "mfd5",
    camera = {
        class = "OspreyFlir::ccCamera",
        script = "FlirPort/flir_camera_init.lua",
        target = "6",
    },
    update = function(dt)
        if not sent then
            sent = true
            send_config()
        end
        hold_spot(dt)
    end,
}
