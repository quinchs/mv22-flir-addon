local ok, why = pcall(function()
    local folder = require("lfs").writedir() .. "Scripts\\OspreyFlir\\"
    package.cpath = package.cpath .. ";" .. folder .. "?.dll"
    require("OspreyFlir")
end)

if ok then
    log.write("OspreyFlir", log.INFO, "camera DLL loaded")
else
    log.write("OspreyFlir", log.ERROR, "camera DLL not loaded: " .. tostring(why))
end
