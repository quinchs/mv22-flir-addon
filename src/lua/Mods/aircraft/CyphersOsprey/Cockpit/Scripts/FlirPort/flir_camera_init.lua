dofile(LockOn_Options.common_script_path .. "devices_defs.lua")

indicator_type = indicator_types.COMMON
purposes = { 100 }
init_pageID = 1
page_subsets = { [1] = LockOn_Options.script_path .. "FlirPort/flir_camera_page.lua" }
pages = { { 1 } }
