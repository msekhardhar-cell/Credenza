-- Keeping the position while a video plays.

-- How much of a video was seen when it counts as watched, in percent.
local WATCHED = tonumber(mp.get_opt("hub-watched")) or 90
-- How often to keep the position, in seconds. mpv forgets it when it goes on with a video, and
-- would only write it down again on leaving, which it may not come to.
local KEEP_EVERY = 60

-- Whether mpv is to keep the position of this video, as long as it was not watched.
local keeps = false
local watched = false

local function set_watched(now)
    if not keeps or now == watched then
        return
    end
    watched = now
    -- For every way there is to leave.
    mp.set_property_bool("file-local-options/save-position-on-quit", not watched)
    if watched then
        mp.commandv("delete-watch-later-config")
    end
end

mp.register_event("file-loaded", function()
    watched = false
    keeps = mp.get_property_bool("save-position-on-quit", false)
end)

mp.observe_property("percent-pos", "number", function(_, percent)
    if percent then
        set_watched(percent >= WATCHED)
    end
end)

mp.add_periodic_timer(KEEP_EVERY, function()
    if keeps and not watched and mp.get_property("path") then
        mp.commandv("write-watch-later-config")
    end
end)
