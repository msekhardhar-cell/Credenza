-- Where the hub-compositor has the colors of the video around it, there is nothing black beside a wide
-- one either. An mpv that does not know this has the borders as before.
if os.getenv("HUB_GLOW") then
    -- Not "none" for the borders: that leaves in them what was in this memory, once the window has
    -- another size.
    mp.set_property("options/background-color", "#00000000")
end
