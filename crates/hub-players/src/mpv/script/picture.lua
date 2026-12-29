-- Ending when there is a picture that cannot be shown. mpv would go on with the sound alone, and without a
-- window nobody would know why, or how to end it.

local NO_PICTURE = tonumber(mp.get_opt("hub-no-picture"))

mp.register_event("file-loaded", function()
    if not NO_PICTURE or mp.get_property("options/vid") == "no" then
        return
    end
    local has_picture = false
    for _, track in ipairs(mp.get_property_native("track-list", {})) do
        if track.type == "video" and not track.image and not track.albumart then
            if track.selected then
                return
            end
            has_picture = true
        end
    end
    if has_picture then
        mp.commandv("quit", NO_PICTURE)
    end
end)
