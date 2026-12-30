-- The controls over a video, in the look of the music-player, for a gamepad, a keyboard and a
-- mouse. They take the place of what mpv shows by itself. See wiki/Video.md and ADR-0040.

local utils = require("mp.utils")

local WHITE, SOFT, DARK, PANEL = "F2F2F2", "C0C0C8", "101014", "17171C"
-- As the bars over and under a wide picture.
local SHADE = "000000"

-- How long the controls stay without a button being pressed, in seconds, and how long the bar
-- alone does after going elsewhere.
local STAY, STAY_BAR = 4, 1.5
-- The same for the settings, as one looks at the subtitles after changing them.
local STAY_SETTINGS = 10
-- Going elsewhere in the video, as the music-player does it in a track (src/seek.rs there), so both
-- change together. How far one press goes, in seconds.
local STEP = 10
-- How long a button is held before it goes on, in seconds; how fast it then begins, in seconds of
-- the video per second, and how many times faster it is after each second.
local HOLD_AFTER, SLOWEST, FASTER = 0.4, 10, 2
-- The most there is: all of the video in so many seconds, but at least so fast.
local ALL_IN, FASTEST = 15, 30
-- A button that is held is heard of all the time. Without that for so long, in seconds, it is not.
local SILENCE = 0.3
-- The next episode is announced this long before the end of one, unless that is a short clip.
local ANNOUNCE, SHORTEST = 15, 120
-- How often a button that is held moves in a list, in seconds.
local MOVE_EVERY = 0.13
-- Where the subtitles are while there is something in their place, in percent of the height:
-- over the title, and over the picture of a moment.
local SUBTITLES_AT, SUBTITLES_HIGHER = 72, 53
-- The place in an episode its picture is of.
local PICTURE_AT = "25%"
-- How long making a picture may take, in seconds.
local PICTURE_TAKES = 6

-- What Hub says: the videos in the order of the playlist, the names of languages, texts, and what
-- can be chosen step by step, each as mpv has it and what to call it.
local function read_about()
    local path = mp.get_opt("hub-about")
    local file = path and io.open(path, "rb")
    local about = file and utils.parse_json(file:read("*a"))
    if file then
        file:close()
    end
    about = type(about) == "table" and about or {}
    return about.videos or {}, about.languages or {}, about.texts or {}, about.steps or {}
end
local videos, languages, texts, steps = read_about()

-- What is open: "controls", "seek" for the bar alone, "list", "episodes", or nothing.
local view = nil
-- What is on the screen, which fades after it was closed, and how much of it there is.
local drawn, opacity = nil, 0
-- When to close what is open by itself.
local closes_at = math.huge
-- Whether the buttons under the bar have the focus, and which of them.
local on_buttons, button_at = false, 1
-- The list that is open, or was: its items, the one with the focus, the first in sight, the button
-- it belongs to, and the list it was opened from.
local list = nil
-- The episode with the focus and the first in sight, counted from 1.
local episode_at, episode_first = 1, 1
-- What to open again when a list closes.
local came_from = nil
-- The button to the side that is down: which way, and since when.
local pressed = nil
-- Going through the video, while that button is held.
local hold = nil
-- Where one is going, until mpv is there.
local aim = nil
-- Where the mouse points at on the bar, in seconds.
local pointed = nil
-- Whether the next episode is announced, and whether that was sent away.
local announced, sent_away = false, false
local loaded_at = -math.huge

local function clamp(value, least, most)
    return math.max(least, math.min(most, value))
end

local function duration() return mp.get_property_number("duration", 0) end

local function position()
    return hold and hold.to or aim or mp.get_property_number("time-pos", 0)
end

local function playlist_at() return mp.get_property_number("playlist-pos-1", 1) end

local function playlist_count() return mp.get_property_number("playlist-count", 0) end

local function clock(seconds)
    seconds = math.max(0, math.floor(seconds + 0.5))
    local hours, minutes = math.floor(seconds / 3600), math.floor(seconds / 60) % 60
    if duration() >= 3600 or hours > 0 then
        return string.format("%d:%02d:%02d", hours, minutes, seconds % 60)
    end
    return string.format("%d:%02d", minutes, seconds % 60)
end

--
-- Drawing. Everything is placed on a screen that is 1080 high, whatever the real one is.
--

local layer = mp.create_osd_overlay("ass-events")
-- The size of the screen, and how large a pixel of the real one is on it.
local W, H, PIXEL = 1920, 1080, 1
-- The least width there has to be.
local NARROWEST = 1400
local EDGE = 96
local out = {}
-- What a mouse can click on: the latest is on top.
local zones = {}
local font = mp.get_property("osd-font", "sans-serif")

-- The usual name stands for the font of the system, but mpv can take one for it that lacks
-- digits. Fontconfig knows the name of the right one, where there is Fontconfig.
if font == "sans-serif" then
    mp.command_native_async({
        name = "subprocess", playback_only = false, capture_stdout = true, capture_stderr = true,
        args = {"fc-match", "--format=%{family[0]}", font},
    }, function(success, result)
        if success and result.status == 0 and result.stdout ~= "" then
            font = result.stdout
            -- Subtitles have the same trouble.
            if mp.get_property("sub-font") == "sans-serif" then
                mp.set_property("sub-font", font)
            end
        end
    end)
end

local function measure_screen()
    local width, height = mp.get_osd_size()
    if not width or width <= 0 or height <= 0 then
        return false
    end
    PIXEL = math.max(1080 / height, NARROWEST / width)
    W, H = width * PIXEL, height * PIXEL
    layer.res_x, layer.res_y = W, H
    return true
end

local function style(color, amount)
    return string.format("\\bord0\\shad0\\1c&H%s%s%s&\\1a&H%02X&", color:sub(5, 6),
        color:sub(3, 4), color:sub(1, 2), math.floor((1 - amount * opacity) * 255 + 0.5))
end

local function shape(x, y, path, color, amount)
    out[#out + 1] = string.format("{\\an7\\pos(%.2f,%.2f)%s\\p1}%s{\\p0}", x, y,
        style(color, amount or 1), path)
end

local function box(x, y, w, h, radius, color, amount)
    local r = math.min(radius, w / 2, h / 2)
    local k = r * 0.4477
    shape(x, y, string.format("m %.2f 0 l %.2f 0 b %.2f 0 %.2f %.2f %.2f %.2f l %.2f %.2f "
        .. "b %.2f %.2f %.2f %.2f %.2f %.2f l %.2f %.2f b %.2f %.2f 0 %.2f 0 %.2f l 0 %.2f "
        .. "b 0 %.2f %.2f 0 %.2f 0",
        r, w - r, w - k, w, k, w, r, w, h - r, w, h - k, w - k, h, w - r, h, r, h, k, h,
        h - k, h - r, r, k, k, r), color, amount)
end

-- The size is that of the letters, where the font counts the height of a line.
local function letters(size, weight)
    return string.format("\\fn%s\\fs%.2f\\b%d", font, size * 1.36, weight)
end

-- Writes `words` at a point; `anchor` says which point of them that is, as on a number pad.
local function text(x, y, words, size, color, anchor, weight)
    out[#out + 1] = string.format("{\\an%d\\pos(%.2f,%.2f)\\q2%s%s}%s", anchor, x, y,
        letters(size, weight or 500), style(color, 1), mp.command_native({"escape-ass", words}))
end

local widths, widths_known = {}, 0
local function width(words, size, weight)
    local key = size .. "/" .. (weight or 500) .. "/" .. words
    if not widths[key] then
        if widths_known > 1000 then
            widths, widths_known = {}, 0
        end
        local probe = mp.create_osd_overlay("ass-events")
        probe.res_x, probe.res_y, probe.compute_bounds, probe.hidden = W, H, true, true
        probe.data = string.format("{\\an7\\pos(0,0)\\q2\\bord0\\shad0%s}%s",
            letters(size, weight or 500), mp.command_native({"escape-ass", words}))
        local bounds = probe:update()
        widths[key] = bounds and bounds.x1 or #words * size / 2
        widths_known = widths_known + 1
    end
    return widths[key]
end

-- As much of `words` as fits into `most`.
local function fit(words, size, weight, most)
    if width(words, size, weight) <= most then
        return words
    end
    local parts = {}
    for letter in words:gmatch("[%z\1-\127\194-\244][\128-\191]*") do
        parts[#parts + 1] = letter
    end
    local least, over = 0, #parts
    while over - least > 1 do
        local middle = math.floor((least + over) / 2)
        if width(table.concat(parts, "", 1, middle) .. "…", size, weight) <= most then
            least = middle
        else
            over = middle
        end
    end
    return table.concat(parts, "", 1, least) .. "…"
end

-- Darkness that rises from the bottom, so that what is on it can be read on any picture. Its
-- strips are whole pixels, or there would be lines between them.
local function shade(height, most, power)
    local strip = math.max(1, math.floor(6 / PIXEL + 0.5)) * PIXEL
    local count = math.floor(height / strip)
    for i = 1, count do
        local path = string.format("m 0 0 l %.3f 0 %.3f %.3f 0 %.3f", W, W, strip, strip)
        shape(0, H - (count - i + 1) * strip, path, SHADE, most * (i / count) ^ power)
    end
end

-- Icons, in a square of 24.
local function icon(name, x, y, size, color, back)
    local z = size / 24
    local function part(a, b, w, h, radius, other)
        box(x + a * z, y + b * z, w * z, h * z, radius * z, other or color)
    end
    local function outline(points, other)
        local path = {}
        for i = 1, #points, 2 do
            path[#path + 1] = string.format("%s %.2f %.2f", i == 1 and "m" or "l",
                points[i] * z, points[i + 1] * z)
        end
        shape(x, y, table.concat(path, " "), other or color)
    end
    if name == "pause" then
        part(6, 4.5, 4.2, 15, 1)
        part(13.8, 4.5, 4.2, 15, 1)
    elseif name == "play" then
        outline({6, 3.5, 20.5, 12, 6, 20.5})
    elseif name == "settings" then
        local teeth = {}
        for i = 0, 7 do
            local middle = i * math.pi / 4
            for _, corner in ipairs({{-0.27, 7.6}, {-0.17, 10.6}, {0.17, 10.6}, {0.27, 7.6}}) do
                teeth[#teeth + 1] = 12 + corner[2] * math.cos(middle + corner[1])
                teeth[#teeth + 1] = 12 + corner[2] * math.sin(middle + corner[1])
            end
        end
        outline(teeth)
        part(8.6, 8.6, 6.8, 6.8, 3.4, back)
    elseif name == "chapters" then
        for i = 0, 2 do
            part(3, 5 + i * 6, 3, 2.6, 1.3)
            part(8, 5 + i * 6, 13, 2.6, 1.3)
        end
    elseif name == "episodes" then
        part(5, 2.5, 14, 2, 1)
        part(3.5, 6, 17, 2, 1)
        part(2, 9.5, 20, 12, 2.5)
        outline({10, 12.3, 15, 15.5, 10, 18.7}, back)
    elseif name == "check" then
        outline({4, 12.6, 5.9, 10.7, 10, 14.8, 18.6, 6.2, 20.5, 8.1, 10, 18.6})
    end
end

--
-- Pictures: small ones of a moment in a video. mpv has no such thing, so another mpv makes
-- them, one at a time.
--

-- Where they are written: next to the socket, which is in memory, or to what Hub says.
local PICTURES = mp.get_property("input-ipc-server", "")
if PICTURES == "" then
    PICTURES = mp.get_opt("hub-about") or ""
end
-- Those there are, by name: the file, the size, and what it shows.
local pictures = {}
-- Those that cannot be made.
local impossible = {}
local making = nil
-- What is placed where now, by the number of the overlay.
local placed = {}
local mark_dirty

-- Makes the corners of a picture round.
local function round_corners(pixels, w, h, radius)
    local stride = w * 4
    local function corner(row, left)
        local missing = radius - math.sqrt(radius ^ 2 - (radius - row - 0.5) ^ 2)
        local made = {}
        for i = 0, radius - 1 do
            local x = left and i or radius - 1 - i
            made[#made + 1] = clamp(x + 1 - missing, 0, 1)
        end
        return made
    end
    local function faded(from, amounts)
        local bytes = {pixels:byte(from, from + #amounts * 4 - 1)}
        for i = 1, #bytes do
            bytes[i] = math.floor(bytes[i] * amounts[math.floor((i - 1) / 4) + 1] + 0.5)
        end
        return string.char(unpack(bytes))
    end
    local rows = {}
    for y = 0, h - 1 do
        local row = math.min(y, h - 1 - y)
        local from = y * stride + 1
        if row < radius then
            rows[#rows + 1] = faded(from, corner(row, true))
                .. pixels:sub(from + radius * 4, from + stride - radius * 4 - 1)
                .. faded(from + stride - radius * 4, corner(row, false))
        elseif row == radius and y < h / 2 then
            rows[#rows + 1] = pixels:sub(from, from + (h - 2 * radius) * stride - 1)
        end
    end
    return table.concat(rows)
end

-- Where a picture is made. mpv must not read a file while it is written, which ends mpv.
local function unfinished(name) return PICTURES .. "." .. name .. ".new" end

local function finish_picture(from, file, w, h)
    local input = io.open(from, "rb")
    local pixels = input and input:read("*a")
    if input then
        input:close()
    end
    if not pixels or #pixels ~= w * h * 4 then
        return false
    end
    local output = io.open(from, "wb")
    if not output then
        return false
    end
    output:write(round_corners(pixels, w, h, math.floor(math.min(12 / PIXEL, w / 4, h / 4))))
    output:close()
    if os.rename(from, file) then
        return true
    end
    -- On Windows only where there is none yet.
    os.remove(file)
    return os.rename(from, file) ~= nil
end

-- Has a picture made of the moment `at` of the file at `path`, `w` to `h` in real pixels. It is of
-- the video track that mpv would take, or of `track`.
local function make_picture(name, path, at, w, h, track)
    local file = PICTURES .. "." .. name
    local filter = string.format("lavfi=[scale=%d:%d:force_original_aspect_ratio=increase,"
        .. "crop=%d:%d,format=bgra]", w, h, w, h)
    making = {name = name}
    local mine = making
    local command = mp.command_native_async({
        name = "subprocess",
        playback_only = false,
        args = {
            "mpv", "--no-config", "--no-terminal", "--load-scripts=no", "--osc=no", "--ytdl=no",
            "--audio=no", "--sub=no", "--hr-seek=no", "--hwdec=no", "--start=" .. at,
            "--vid=" .. (track or "auto"),
            "--frames=1", "--vd-lavc-skiploopfilter=all", "--vd-lavc-fast",
            "--sws-scaler=bilinear", "--vf=" .. filter, "--ovc=rawvideo", "--of=image2",
            "--ofopts=update=1", "--o=" .. unfinished(name), "--", path,
        },
    }, function(success, result)
        mine.timeout:kill()
        making = nil
        local made = success and result.status == 0 and finish_picture(unfinished(name), file, w, h)
        if made then
            pictures[name] = {
                file = file, w = w, h = h, at = at, track = track, made = mp.get_time(),
            }
        else
            impossible[name] = true
        end
        mark_dirty()
    end)
    mine.timeout = mp.add_timeout(PICTURE_TAKES, function()
        mp.abort_async_command(command)
    end)
end

-- What has to be made next, as arguments for `make_picture`; set while drawing.
local wanted = nil

local function want(name, path, at, w, h, track)
    if PICTURES ~= "" and path and not wanted and not impossible[name] then
        wanted = {name, path, at, w, h, track}
    end
end

local function real(size) return math.max(1, math.floor(size / PIXEL + 0.5)) end

-- Places a picture as the overlay `id`. Pictures cannot fade, so they come after the rest.
local function place(id, picture, x, y, now_placed)
    if opacity < 1 or (view == nil and not announced) then
        return
    end
    x, y = real(x), real(y)
    local key = table.concat({picture.file, picture.made, x, y}, "/")
    now_placed[id] = key
    if placed[id] ~= key then
        mp.command_native({
            name = "overlay-add", id = id, x = x, y = y, file = picture.file, offset = 0,
            fmt = "bgra", w = picture.w, h = picture.h, stride = picture.w * 4,
        })
    end
end

-- The picture of an episode, or nothing until there is one.
local function episode_picture(index, id, x, y, w, h, now_placed)
    local name = string.format("episode-%d-%d", index, real(w))
    box(x, y, w, h, 12, "2A2A30", 1)
    if pictures[name] then
        place(id, pictures[name], x, y, now_placed)
    else
        local path = mp.get_property("playlist/" .. (index - 1) .. "/filename")
        want(name, path, PICTURE_AT, real(w), real(h))
    end
end

--
-- What there is to see.
--

local function video(index)
    local known = videos[index]
    if known then
        return known
    end
    local name = mp.get_property("playlist/" .. (index - 1) .. "/title")
        or mp.get_property("playlist/" .. (index - 1) .. "/filename", "")
    local _, file = utils.split_path(name)
    return {title = file, line = ""}
end

-- The tracks of a type. A picture that comes with the file is no video.
local function tracks(type)
    local found = {}
    for _, track in ipairs(mp.get_property_native("track-list", {})) do
        if track.type == type and not track.albumart and not track.image then
            found[#found + 1] = track
        end
    end
    return found
end

-- What to call a track: its language, and what else the file says about it.
local function track_name(track, among)
    local code = (track.lang or ""):lower()
    local language = languages[code] or languages[code:match("^%a+") or ""] or track.lang
    local title = track.title
    if title and language and title:lower():find(language:lower(), 1, true) then
        language = nil
    end
    local name = language and title and language .. " · " .. title or language or title
    if name then
        return name
    end
    return texts[among] .. " " .. track.id
end

local function current_track(type)
    for _, track in ipairs(tracks(type)) do
        if track.selected and (track["main-selection"] or 0) == 0 then
            return track
        end
    end
end

local open_list

-- The buttons under the bar: only for what this video has.
local function buttons()
    local found = {}
    local function add(name, open)
        found[#found + 1] = {name = name, open = open}
    end
    if #tracks("sub") > 0 or #tracks("audio") > 1 or #tracks("video") > 1 then
        add("settings", function() open_list("settings") end)
    end
    if mp.get_property_number("chapters", 0) > 1 then
        add("chapters", function() open_list("chapters") end)
    end
    if playlist_count() > 1 then
        add("episodes", function() open_list("episodes") end)
    end
    return found
end

local function chapter_places()
    local places, length = {}, duration()
    for _, chapter in ipairs(mp.get_property_native("chapter-list", {})) do
        local at = length > 0 and chapter.time / length or 0
        -- Closer ones would be nothing but gaps.
        if at > (places[#places] or 0) + 0.008 and at < 0.995 then
            places[#places + 1] = at
        end
    end
    return places
end

local BAR_AT = 168
local function bar_ends() return EDGE + 132, W - EDGE - 132 end

local function draw_bar(thick, knob)
    local left, right = bar_ends()
    local y, w, length = H - BAR_AT, right - left, duration()
    local at = length > 0 and clamp(position() / length, 0, 1) or 0
    local places = chapter_places()
    places[#places + 1] = 1
    local from = 0
    for i, to in ipairs(places) do
        local a = left + from * w + (i > 1 and 3 or 0)
        local b = left + to * w - (i < #places and 3 or 0)
        box(a, y - thick / 2, b - a, thick, thick / 2, WHITE, 0.3)
        local filled = math.min(b, left + at * w)
        if filled > a then
            box(a, y - thick / 2, filled - a, thick, thick / 2, WHITE)
        end
        from = to
    end
    box(left + at * w - knob / 2, y - knob / 2, knob, knob, knob / 2, WHITE)
    text(EDGE, y, clock(position()), 26, WHITE, 4)
    if length > 0 then
        text(W - EDGE, y, "-" .. clock(length - position()), 26, SOFT, 6)
    end
    zones[#zones + 1] = {
        x = left - 10, y = y - 26, w = w + 20, h = 52,
        hover = function(x) pointed = clamp((x - left) / w, 0, 1) * length end,
        click = function(x)
            mp.commandv("no-osd", "seek", clamp((x - left) / w, 0, 1) * length, "absolute")
        end,
    }
end

-- The picture and the time of the moment `at`, over its place on the bar.
local function draw_preview(at, now_placed)
    local left, right = bar_ends()
    local length = duration()
    if length <= 0 then
        return
    end
    local aspect = mp.get_property_number("video-params/aspect", 16 / 9)
    local w, h = 416, 416 / aspect
    if h > 234 then
        w, h = 234 * aspect, 234
    end
    local x = left + at / length * (right - left)
    local picture = pictures.moment
    local track = #tracks("video") > 1 and (current_track("video") or {}).id or nil
    if picture and picture.track ~= track then
        picture = nil
    end
    if not picture or not picture.at or math.abs(tonumber(picture.at) - at) > 1 then
        want("moment", mp.get_property("path"), string.format("%.1f", at), real(w), real(h), track)
    end
    if picture and picture.at then
        place(1, picture, clamp(x - w / 2, EDGE, W - EDGE - w), H - BAR_AT - 66 - h, now_placed)
    end
    local label = clock(at)
    local half = width(label, 34, 700) / 2
    text(clamp(x, EDGE + half, W - EDGE - half), H - BAR_AT - 24, label, 34, WHITE, 2, 700)
end

local function draw_buttons(focus)
    local size, gap = 64, 16
    local shown = buttons()
    -- At the right, under the end of the bar.
    local x, y = W - EDGE - #shown * (size + gap) + gap, H - 122
    for i, button in ipairs(shown) do
        local on = i == focus
        box(x, y, size, size, size / 2, WHITE, on and 1 or 0.14)
        icon(button.name, x + 16, y + 16, 32, on and DARK or WHITE, on and WHITE or "2A2A30")
        button.x = x
        if drawn == "list" and list.button == button.name then
            list.x = x
        end
        zones[#zones + 1] = {
            x = x, y = y, w = size, h = size,
            hover = function()
                if view == "controls" then
                    on_buttons, button_at = true, i
                end
            end,
            click = function()
                on_buttons, button_at = true, i
                button.open()
            end,
        }
        x = x + size + gap
    end
end

local draw = {}

function draw.controls(now_placed)
    shade(560, 0.92, 1.1)
    if hold or pointed then
        draw_bar(14, 30)
        draw_preview(hold and hold.to or pointed, now_placed)
        if hold then
            return
        end
    else
        local playing = video(playlist_at())
        text(EDGE, H - 214, fit(playing.title, 54, 700, W - 2 * EDGE), 54, WHITE, 1, 700)
        text(EDGE, H - 280, playing.line or "", 26, SOFT, 1)
        draw_bar(8, on_buttons and 14 or 22)
    end
    draw_buttons(on_buttons and button_at or 0)
    -- What A does, as on the button of the music-player.
    icon(mp.get_property_bool("pause") and "play" or "pause", EDGE - 4, H - 114, 48, WHITE)
end

function draw.seek(now_placed)
    shade(560, 0.92, 1.1)
    draw_bar(14, 30)
    if hold then
        draw_preview(hold.to, now_placed)
    end
end

local ROW, ROWS = 68, 8
-- How much room a value has that is chosen step by step, with the arrows around it.
local STEPS_WIDE = 190

local function list_high() return math.min(ROWS, #list.items) * ROW + 24 end

-- A value between two arrows, which can be clicked on. There is none where it does not go on.
local function draw_steps(item, index, right, top, on)
    local color, middle = on and DARK or SOFT, top + ROW / 2
    text(right - STEPS_WIDE / 2, middle, item.right, 26, color, 5)
    for way, at in pairs({[-1] = right - STEPS_WIDE, [1] = right}) do
        if item.goes(way) then
            text(at, middle - 3, way < 0 and "‹" or "›", 36, color, way < 0 and 4 or 6)
            zones[#zones + 1] = {
                x = at - (way < 0 and 20 or 40), y = top, w = 60, h = ROW,
                click = function() list.at = index; item.step(way) end,
            }
        end
    end
end

function draw.list()
    -- What there is can have changed.
    if list.make then
        list.items = list.make()
        list.at = clamp(list.at, 1, math.max(1, #list.items))
    end
    shade(700, 0.95, 0.9)
    draw_bar(8, 14)
    draw_buttons(button_at)
    local rows = math.min(ROWS, #list.items)
    list.first = clamp(list.first, list.at - rows + 1, list.at)
    -- Room for the mark at the one that is chosen, where one is.
    local before = list.make and 40 or 76
    local w = list.make and 620 or 300
    local rights = {}
    for i, item in ipairs(list.items) do
        local more = 0
        if item.step then
            more = STEPS_WIDE + 40
        elseif item.right then
            rights[i] = fit(item.right, 26, 500, 480)
            more = width(rights[i], 26) + 40
        end
        w = math.max(w, width(item.label, 28) + more + before + 44)
    end
    w = math.min(w, 900)
    local h = list_high()
    local x, y = math.min(list.x or EDGE, W - EDGE - w), H - 200 - h
    box(x, y, w, h, 22, PANEL, 0.94)
    for row = 1, rows do
        local index = list.first + row - 1
        local item = list.items[index]
        local top = y + 12 + (row - 1) * ROW
        local on = index == list.at
        if on then
            box(x + 12, top, w - 24, ROW, 14, WHITE)
        end
        local more = item.step and STEPS_WIDE + 40 or 0
        if rights[index] then
            more = width(rights[index], 26) + 40
            text(x + w - 40, top + ROW / 2, rights[index], 26, on and DARK or SOFT, 6)
        end
        text(x + before, top + ROW / 2, fit(item.label, 28, 500, w - before - 40 - more), 28,
            on and DARK or WHITE, 4)
        if item.chosen then
            icon("check", x + 30, top + 20, 28, on and DARK or WHITE)
        end
        zones[#zones + 1] = {
            x = x + 12, y = top, w = w - 24, h = ROW,
            hover = function() list.at = index end,
            click = function()
                list.at = index
                if not item.step then
                    list.choose()
                end
            end,
        }
        if item.step then
            draw_steps(item, index, x + w - 40, top, on)
        end
    end
end

local CARD, CARD_HIGH, GAP = 320, 180, 32

local function cards_in_sight()
    return math.max(1, math.floor((W - 2 * EDGE + GAP) / (CARD + GAP)))
end

function draw.episodes(now_placed)
    shade(700, 0.95, 0.9)
    local count, sight = playlist_count(), cards_in_sight()
    episode_first = clamp(episode_first, episode_at - sight + 1, episode_at)
    episode_first = clamp(episode_first, 1, math.max(1, count - sight + 1))
    local y = H - 356
    text(EDGE, y - 34, video(episode_at).season or texts.episodes, 34, WHITE, 1, 700)
    for i = 0, math.min(sight, count) - 1 do
        local index = episode_first + i
        local episode, on = video(index), index == episode_at
        local x = EDGE + i * (CARD + GAP)
        if on then
            box(x - 7, y - 7, CARD + 14, CARD_HIGH + 14, 18, WHITE)
        end
        episode_picture(index, 10 + i, x, y, CARD, CARD_HIGH, now_placed)
        local seen = episode.seen or 0
        if seen > 0 then
            box(x, y + 198, CARD, 6, 3, WHITE, 0.3)
            box(x, y + 198, math.max(6, CARD * seen), 6, 3, WHITE)
        end
        local name = episode.number and episode.number .. "   " .. episode.title or episode.title
        local weight = on and 700 or 500
        text(x, y + 216, fit(name, 26, weight, CARD), 26, on and WHITE or SOFT, 7, weight)
        zones[#zones + 1] = {
            x = x, y = y, w = CARD, h = CARD_HIGH + 70,
            hover = function() episode_at = index end,
            click = function()
                episode_at = index
                mp.set_property_number("playlist-pos-1", index)
            end,
        }
    end
end

function draw.next(now_placed)
    local index = playlist_at() + 1
    local episode = video(index)
    local w, h = 700, 205
    local x, y = W - EDGE - w, H - 290
    box(x, y, w, h, 24, PANEL, 0.92)
    episode_picture(index, 1, x + 18, y + 18, 300, 169, now_placed)
    text(x + 344, y + 40, fit(episode.line or "", 24, 500, 320), 24, SOFT, 7)
    text(x + 344, y + 74, fit(episode.title, 36, 700, 320), 36, WHITE, 7, 700)
    local gone = 1 - clamp(mp.get_property_number("time-remaining", 0) / ANNOUNCE, 0, 1)
    box(x + 344, y + 148, 320, 8, 4, WHITE, 0.3)
    box(x + 344, y + 148, math.max(8, 320 * gone), 8, 4, WHITE)
    zones[#zones + 1] = {
        x = x, y = y, w = w, h = h,
        click = function() mp.commandv("playlist-next") end,
    }
end

local dirty = false
-- What the mouse is over, once it is known what there is.
local point_again = nil
function mark_dirty() dirty = true end

-- Has the subtitles make room, without mpv keeping that for the video.
local usual_place, moved_to = nil, nil
local function move_subtitles(to)
    if to == moved_to then
        return
    end
    moved_to = to
    if to then
        if not usual_place then
            usual_place = mp.get_property_number("sub-pos", 100)
            mp.commandv("no-osd", "change-list", "watch-later-options", "remove", "sub-pos")
        end
        mp.set_property_number("sub-pos", math.min(usual_place, to))
    else
        mp.set_property_number("sub-pos", usual_place)
        mp.commandv("no-osd", "change-list", "watch-later-options", "append", "sub-pos")
        usual_place = nil
    end
end

local function redraw()
    dirty = false
    out, zones, wanted = {}, {}, nil
    local now_placed = {}
    local preview = hold or pointed and view == "controls"
    if view == "list" and list.make and measure_screen() then
        -- Over the settings, to see what changes.
        move_subtitles(math.floor((H - 220 - list_high()) / H * 100))
    else
        move_subtitles(view and (preview and SUBTITLES_HIGHER or SUBTITLES_AT) or nil)
    end
    if drawn and measure_screen() then
        draw[drawn](now_placed)
        layer.data = table.concat(out, "\n")
        layer:update()
    else
        layer:remove()
    end
    for id in pairs(placed) do
        if not now_placed[id] then
            mp.command_native({name = "overlay-remove", id = id})
        end
    end
    placed = now_placed
    if point_again then
        local point = point_again
        point_again = nil
        point()
    end
    if wanted and not making then
        make_picture(unpack(wanted, 1, 6))
    end
end

mp.register_idle(function()
    if dirty then
        redraw()
    end
end)

--
-- Opening and closing.
--

local bind_open

local fading
fading = mp.add_periodic_timer(1 / 30, function()
    local shown = view or announced and "next"
    opacity = clamp(opacity + (shown and 0.2 or -0.15), 0, 1)
    if opacity == 0 then
        drawn = nil
    end
    if opacity == (shown and 1 or 0) then
        fading:kill()
    end
    mark_dirty()
end)
fading:kill()

-- To be called whenever something else is to be on the screen.
local function changed()
    local shown = view or announced and "next" or nil
    if shown then
        drawn = shown
    end
    if opacity ~= (shown and 1 or 0) then
        fading:resume()
    end
    bind_open(view ~= nil and view ~= "seek")
    mark_dirty()
end

-- Has what is open stay for a while from now on.
local function stay_open()
    closes_at = mp.get_time() + (view == "list" and list.make and STAY_SETTINGS or STAY)
end

local function open(what, stay)
    view = what
    stay_open()
    if stay then
        closes_at = mp.get_time() + stay
    end
    pointed = nil
    changed()
end

local function close()
    view, came_from = nil, nil
    changed()
end

local function open_controls()
    on_buttons = false
    button_at = 1
    open("controls")
end

-- Closes a list, and shows what was there before.
local function leave_list()
    local parent = view == "list" and list.parent
    if parent then
        open_list(parent.name)
        list.at = parent.at
        return
    end
    local before = came_from
    came_from = nil
    if before == "controls" then
        open("controls")
    else
        close()
    end
end

local function show_bar()
    if view == nil or view == "seek" then
        open("seek", STAY_BAR)
    else
        stay_open()
        mark_dirty()
    end
end

-- Sets something for as long as this video plays; mpv has it back as it was after that.
local function set_for_now(property, value)
    mp.set_property("file-local-options/" .. property, tostring(value))
end

local function track_items(type, property, among)
    local items = {}
    local chosen = current_track(type)
    if type == "sub" then
        items[1] = {
            label = texts.off,
            chosen = not chosen,
            act = function() set_for_now(property, "no") end,
        }
    end
    for _, track in ipairs(tracks(type)) do
        items[#items + 1] = {
            label = track_name(track, among),
            right = track["demux-w"] and track["demux-h"]
                and track["demux-w"] .. "×" .. track["demux-h"] or nil,
            chosen = chosen and chosen.id == track.id,
            act = function() set_for_now(property, track.id) end,
        }
    end
    return items
end

-- Something that is chosen step by step among `values`.
local function step_item(label, property, values)
    local now = mp.get_property_number(property, 0)
    local item = {label = label, right = string.format("%g", now)}
    -- The next one each way. What mpv.conf says can be between two.
    local nearest = {}
    for _, value in ipairs(values) do
        if math.abs(value[1] - now) < 0.001 then
            item.right = value[2]
        elseif value[1] < now then
            nearest[-1] = value[1]
        else
            nearest[1] = nearest[1] or value[1]
        end
    end
    function item.goes(way) return nearest[way] ~= nil end
    function item.step(way)
        if nearest[way] then
            set_for_now(property, nearest[way])
        end
    end
    return item
end

-- What can be set for this video while it plays.
local function setting_items()
    local items = {}
    local function add(type, name, least)
        if #tracks(type) >= least then
            local track = current_track(type)
            items[#items + 1] = {
                label = texts[name], right = track and track_name(track, name) or texts.off,
                opens = name,
            }
        end
    end
    add("video", "video", 2)
    add("audio", "audio", 2)
    add("sub", "subtitles", 1)
    if current_track("sub") then
        items[#items + 1] = step_item(texts.subtitle_size, "sub-scale", steps.subtitle_size or {})
        items[#items + 1] = step_item(texts.subtitle_delay, "sub-delay", steps.subtitle_delay or {})
    end
    return items
end

local function chapter_items()
    local items = {}
    local now = mp.get_property_number("chapter", -1)
    for i, chapter in ipairs(mp.get_property_native("chapter-list", {})) do
        local title = chapter.title ~= "" and chapter.title or tostring(i)
        items[i] = {
            label = title,
            right = clock(chapter.time),
            chosen = i - 1 == now,
            act = function() mp.set_property_number("chapter", i - 1) end,
        }
    end
    return items
end

-- Opens a list; `parent` is the one to go back to, if it is not from a button.
function open_list(name, parent)
    if view ~= "list" and view ~= "episodes" then
        came_from = view
    end
    local belongs = (name == "chapters" or name == "episodes") and name or "settings"
    for i, button in ipairs(buttons()) do
        if button.name == belongs then
            button_at = i
        end
    end
    if name == "episodes" then
        episode_at = playlist_at()
        open("episodes")
        return
    end
    local items, make
    if name == "settings" then
        make = setting_items
        items = make()
    elseif name == "video" then
        items = track_items("video", "vid", name)
    elseif name == "subtitles" then
        items = track_items("sub", "sid", name)
    elseif name == "audio" then
        items = track_items("audio", "aid", name)
    else
        items = chapter_items()
    end
    list = {
        name = name, button = belongs, parent = parent, items = items, make = make, at = 1, first = 1,
    }
    for i, item in ipairs(items) do
        if item.chosen then
            list.at = i
        end
    end
    function list.choose()
        local item = list.items[list.at]
        if item.step then
            item.step(1)
        elseif item.opens then
            open_list(item.opens, {name = name, at = list.at})
        else
            item.act()
            leave_list()
        end
    end
    open("list")
end

--
-- Going elsewhere in the video.
--

local function seek_to(seconds)
    aim = clamp(seconds, 0, math.max(0, duration() - 1))
    mp.commandv("no-osd", "seek", aim, "absolute")
end

-- The button is up, so nothing moves any more.
local function let_go()
    pressed = nil
    if not hold then
        return
    end
    local held = hold
    hold = nil
    held.timer:kill()
    seek_to(held.to)
    mp.set_property_bool("pause", held.was_paused)
    show_bar()
end

local function start_hold(way)
    local now = mp.get_time()
    hold = {
        to = position(), since = now, last = now, heard = now,
        was_paused = mp.get_property_bool("pause", false),
    }
    mp.set_property_bool("pause", true)
    hold.timer = mp.add_periodic_timer(1 / 20, function()
        local time = mp.get_time()
        -- A gamepad that is gone does not say that the button was let go.
        if time - hold.heard > SILENCE then
            let_go()
            return
        end
        local fastest = math.max(FASTEST, duration() / ALL_IN)
        local speed = math.min(fastest, SLOWEST * FASTER ^ (time - hold.since))
        hold.to = clamp(hold.to + way * speed * (time - hold.last), 0,
            math.max(0, duration() - 5))
        hold.last = time
        show_bar()
    end)
end

local function seek(way, event)
    local now = mp.get_time()
    if duration() <= 0 or not mp.get_property_bool("seekable", false) then
        show_bar()
    elseif event == "down" or event == "press" then
        let_go()
        pressed = event == "down" and {way = way, since = now} or nil
        seek_to(position() + way * STEP)
        show_bar()
    elseif event == "repeat" and pressed and pressed.way == way then
        if hold then
            hold.heard = now
        elseif now - pressed.since >= HOLD_AFTER then
            start_hold(way)
        end
    end
end

--
-- Buttons.
--

local function toggle_pause() mp.commandv("no-osd", "cycle", "pause") end

-- While something of Hub is over the video (ADR-0084), that waits. Gamepads are heard here all the
-- same, but are not meant.
local aside = nil
local deaf_until = 0

local function set_aside(on)
    if on and not aside then
        let_go()
        aside = {was_paused = mp.get_property_bool("pause", false)}
        mp.set_property_bool("pause", true)
    elseif aside and not on then
        mp.set_property_bool("pause", aside.was_paused)
        aside = nil
        -- What brought the user back is not meant for the video either.
        deaf_until = mp.get_time() + 0.3
    end
end

mp.register_script_message("hub-aside", function(on) set_aside(on == "yes") end)
-- Whoever is back at the video goes on with it, whatever became of Hub.
mp.observe_property("focused", "bool", function(_, focused)
    if focused then
        set_aside(false)
    end
end)

local moved_at = 0

-- One step within what is open; a button that is held goes on at a pace one can follow.
local function move(event, step)
    local now = mp.get_time()
    if event == "up" or event == "repeat" and now - moved_at < MOVE_EVERY then
        return
    end
    moved_at = now
    stay_open()
    step()
    mark_dirty()
end

local function sideways(way)
    return function(event)
        if event == "up" then
            let_go()
        elseif view == "episodes" then
            move(event, function()
                episode_at = clamp(episode_at + way, 1, playlist_count())
            end)
        elseif view == "controls" and on_buttons then
            move(event, function() button_at = clamp(button_at + way, 1, #buttons()) end)
        elseif view == "list" then
            local item = list.items[list.at]
            if item and item.step then
                move(event, function() item.step(way) end)
            end
        else
            seek(way, event)
        end
    end
end

local function upwards(way)
    return function(event)
        if hold or event == "up" then
            return
        end
        if view == "list" then
            move(event, function() list.at = clamp(list.at + way, 1, math.max(1, #list.items)) end)
        elseif view == "controls" then
            move(event, function() on_buttons = way > 0 and #buttons() > 0 end)
        elseif view ~= "episodes" and event ~= "repeat" then
            moved_at = mp.get_time()
            open_controls()
        end
    end
end

local function confirm()
    if view == "list" then
        list.choose()
    elseif view == "episodes" then
        if episode_at == playlist_at() then
            leave_list()
        else
            mp.set_property_number("playlist-pos-1", episode_at)
        end
    elseif view == "controls" and on_buttons then
        buttons()[button_at].open()
    elseif view == nil and announced then
        mp.commandv("playlist-next")
    else
        toggle_pause()
    end
end

local function back()
    if view == "list" or view == "episodes" then
        leave_list()
    elseif view == "controls" then
        close()
    elseif announced then
        announced, sent_away = false, true
        changed()
    else
        mp.commandv("quit")
    end
end

-- Opens the settings, or closes them with all that was opened from them. A video without any only
-- has the controls.
local function menu()
    if hold then
        return
    end
    if view == "list" and list.button == "settings" then
        list.parent = nil
        leave_list()
        return
    end
    for _, button in ipairs(buttons()) do
        if button.name == "settings" then
            button.open()
            return
        end
    end
    if view == "controls" then
        close()
    else
        open_controls()
    end
end

-- Select does it once it is let go, as held it is for pictures and videos of the screen: mpv says
-- that it was canceled when another button is pressed meanwhile.
local function menu_let_go(event, canceled)
    if (event == "up" or event == "press") and not canceled then
        menu()
    end
end

local pointer = nil

local function to_point(name)
    for i = #zones, 1, -1 do
        local zone = zones[i]
        local x, y = pointer.x - zone.x, pointer.y - zone.y
        if zone[name] and x >= 0 and y >= 0 and x < zone.w and y < zone.h then
            zone[name](pointer.x)
            return true
        end
    end
    return false
end

local function click()
    if pointer and to_point("click") then
        if view then
            stay_open()
        end
        mark_dirty()
    elseif view == "list" or view == "episodes" then
        leave_list()
    else
        toggle_pause()
    end
end

local function wheel(way)
    return function()
        if view == "episodes" then
            sideways(way)("press")
        elseif view == "list" then
            upwards(way)("press")
        end
    end
end

-- What does what. Everything else is reached by moving to it. Those with `held` are told when they are
-- held and let go.
local BINDINGS = {
    {keys = {"GAMEPAD_DPAD_LEFT", "GAMEPAD_LEFT_STICK_LEFT", "LEFT"}, act = sideways(-1), held = true},
    {keys = {"GAMEPAD_DPAD_RIGHT", "GAMEPAD_LEFT_STICK_RIGHT", "RIGHT"}, act = sideways(1), held = true},
    {keys = {"GAMEPAD_DPAD_UP", "GAMEPAD_LEFT_STICK_UP", "UP"}, act = upwards(-1), held = true},
    {keys = {"GAMEPAD_DPAD_DOWN", "GAMEPAD_LEFT_STICK_DOWN", "DOWN"}, act = upwards(1), held = true},
    {keys = {"GAMEPAD_ACTION_DOWN", "ENTER", "KP_ENTER"}, act = confirm},
    {keys = {"GAMEPAD_ACTION_RIGHT", "ESC"}, act = back},
    {keys = {"GAMEPAD_START"}, act = toggle_pause},
    {keys = {"GAMEPAD_BACK"}, act = menu_let_go, held = true},
    {keys = {"m"}, act = menu},
    {keys = {"MBTN_LEFT"}, act = click},
    {keys = {"WHEEL_UP"}, act = wheel(-1), open_only = true},
    {keys = {"WHEEL_DOWN"}, act = wheel(1), open_only = true},
}

local function each_key(run)
    for _, binding in ipairs(BINDINGS) do
        for _, key in ipairs(binding.keys) do
            local act = binding.act
            if binding.held then
                act = function(happened) binding.act(happened.event, happened.canceled) end
            end
            local meant = act
            act = function(...)
                if not aside and mp.get_time() >= deaf_until then
                    meant(...)
                end
            end
            run(key, act, {complex = binding.held or false}, binding.open_only)
        end
    end
end

-- These are weak: those in the user's input.conf count over them.
each_key(function(key, act, flags, open_only)
    if not open_only then
        mp.add_key_binding(key, "hub-" .. key:lower(), act, flags)
    end
end)

-- While something is open that has the focus, they count over everything.
local bound_open = false
function bind_open(on)
    if on == bound_open then
        return
    end
    bound_open = on
    each_key(function(key, act, flags)
        if on then
            mp.add_forced_key_binding(key, "hub-open-" .. key:lower(), act, flags)
        else
            mp.remove_key_binding("hub-open-" .. key:lower())
        end
    end)
end

--
-- What happens by itself.
--

mp.observe_property("mouse-pos", "native", function(_, mouse)
    if not mouse or not mouse.hover then
        return
    end
    local x, y = mouse.x * PIXEL, mouse.y * PIXEL
    local before = pointer
    pointer = {x = x, y = y}
    -- The first is only where the mouse happens to be.
    if not before or before.x == x and before.y == y or hold then
        return
    end
    pointed = nil
    if view == nil or view == "seek" then
        open_controls()
    end
    stay_open()
    if dirty then
        point_again = function()
            to_point("hover")
            mark_dirty()
        end
    else
        to_point("hover")
    end
    mark_dirty()
end)

mp.observe_property("pause", "bool", function(_, paused)
    if hold or aside or mp.get_time() - loaded_at < 0.3 then
        return
    end
    if paused and (view == nil or view == "seek") then
        open_controls()
    elseif not paused and view == "controls" then
        closes_at = mp.get_time() + 1
    end
    mark_dirty()
end)

mp.register_event("seek", function()
    -- By a key that is not ours. Going on where a video was left is none.
    if mp.get_time() - loaded_at > 0.5 and not hold then
        show_bar()
    end
end)

mp.register_event("playback-restart", function()
    aim = nil
    mark_dirty()
end)

mp.register_event("file-loaded", function()
    loaded_at = mp.get_time()
    aim, announced, sent_away = nil, false, false
    impossible.moment = nil
    if pictures.moment then
        -- It is of another video.
        pictures.moment.at = nil
    end
    pointed = nil
    close()
end)

mp.register_event("end-file", function()
    pressed = nil
    if hold then
        hold.timer:kill()
        mp.set_property_bool("pause", hold.was_paused)
        hold = nil
    end
end)

local function announce_next()
    local left = mp.get_property_number("time-remaining")
    local near = left ~= nil and left <= ANNOUNCE and duration() >= SHORTEST
        and playlist_at() < playlist_count()
    if not near then
        sent_away = false
    end
    near = near and not sent_away
    if near ~= announced then
        announced = near
        changed()
    end
end

local WATCHED_AT = tonumber(mp.get_opt("hub-watched")) or 90

mp.add_periodic_timer(0.25, function()
    announce_next()
    local percent = mp.get_property_number("percent-pos")
    local playing = videos[playlist_at()]
    if percent and playing then
        playing.seen = percent >= WATCHED_AT and 1 or percent / 100
    end
    local settings = view == "list" and list.make
    local waits = (view == "controls" or settings) and mp.get_property_bool("pause")
        or view == "list" and not settings or view == "episodes"
    if view and not hold and not waits and mp.get_time() > closes_at then
        close()
    elseif drawn then
        mark_dirty()
    end
end)

mp.observe_property("osd-dimensions", "native", function()
    widths, widths_known = {}, 0
    mark_dirty()
end)

mp.register_event("shutdown", function()
    for _, picture in pairs(pictures) do
        os.remove(picture.file)
    end
    if making then
        os.remove(unfinished(making.name))
    end
end)
