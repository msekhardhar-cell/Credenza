-- Where the hub-compositor has the colors of the video around it, there is nothing black beside a wide
-- one either. An mpv that does not know this has the borders as before.
if os.getenv("HUB_GLOW") then
    mp.set_property("options/border-background", "none")
end
