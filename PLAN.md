# Kế hoạch: từ một cửa sổ trong desktop thành phiên làm việc của máy

Đích đến là [issue #2](https://github.com/zen8labs/Credenza/issues/2): một máy Linux không có desktop, đăng nhập ở dòng lệnh, chạy `credenza`, và thấy Home.
Khi đó không còn GNOME lo bàn phím, mạng, màn hình và âm thanh, nên Credenza phải tự có những phần đó.

**Trạng thái (2026-12-29):** đã được duyệt. Mọi giai đoạn, 0 đến 6, đã làm xong, mỗi giai đoạn trên một nhánh riêng và chỉ thử trong máy ảo. **Chưa có gì được merge vào `main`.**

| Mục | |
|---|---|
| [1](#1-phạm-vi) | Phạm vi và những gì đã quyết định |
| [2](#2-mô-hình) | Mô hình và quy tắc chung |
| [3](#3-môi-trường-thử) | Máy ảo để thử |
| [4](#4-các-giai-đoạn) | Sáu giai đoạn: người dùng thấy gì, làm gì, thử gì, khi nào xong |
| [5](#5-luật-và-tài-liệu-phải-đổi) | Luật và tài liệu phải đổi |
| [6](#6-rủi-ro) | Rủi ro |
| [7](#7-câu-hỏi-còn-lại) | Câu hỏi còn lại |

## 1. Phạm vi

**Xong nghĩa là:** trong một máy ảo Fedora không cài desktop, người dùng đăng nhập ở dòng lệnh, chạy `credenza`, vào mạng Wi-Fi, chọn màn hình và loa, ghép một thiết bị
Bluetooth, chơi một game ở chế độ toàn màn hình và decorated, rồi tắt máy, hoặc thoát Credenza và về lại dòng lệnh.

| Đã quyết định | |
|---|---|
| Luật của dự án | Được đổi (mục 5) |
| Input | Bàn phím, chuột, tay cầm. **Không** có bộ gõ tiếng Việt |
| Audio | Âm lượng, thiết bị phát, micro |
| Mạng | Crate mới `hub-netmgr`, có cả Bluetooth |
| Display | Chọn màn hình, độ phân giải, tần số quét. **Không** có nội dung riêng cho màn hình thứ hai |
| Phiên làm việc | **Chỉ** tắt máy, khởi động lại, và thoát phần giao diện để về dòng lệnh |
| Nền tảng | Fedora. Đồ hoạ bằng CPU hoặc card tích hợp, chưa cần card rời |
| HDR | Sau giai đoạn 5 |
| Chạy thử | **Chỉ trong máy ảo QEMU/KVM, không bao giờ trên máy thật** |

**Không làm trong kế hoạch này:** màn hình đăng nhập, tự đăng nhập, ngủ, tự tắt màn hình, khoá màn hình, phím âm lượng và độ sáng, polkit agent, máy hai card đồ hoạ, xoay hình,
tỉ lệ, overscan, VRR, lặp lại hình sang màn hình khác, VPN, Wi-Fi doanh nghiệp, gói RPM và image. **Xwayland cũng chưa có:** game chỉ biết X11 không hiện ở đâu cả khi không có desktop.

## 2. Mô hình

`hub-compositor` vẫn là **một chương trình và compositor duy nhất** (ADR-0091), nhưng có hai cách ra màn hình:

| | **Lồng** (hiện nay) | **Trực tiếp** (mới) |
|---|---|---|
| Khi nào | Có `WAYLAND_DISPLAY` hoặc `DISPLAY` | Không có cả hai |
| Hình ra đâu | Một cửa sổ của desktop (winit) | Thẳng ra màn hình (DRM/KMS) |
| Bàn phím, chuột đến từ | Desktop | libinput |
| Quyền dùng thiết bị | Không cần | logind, qua libseat |
| Ai chọn màn hình, tốc độ chuột | Desktop | Credenza |
| Mạng, Bluetooth, âm thanh | Dịch vụ của hệ thống | Vẫn các dịch vụ đó |

Quy tắc cho mọi giai đoạn:

1. **Credenza điều khiển, không làm lại.** Mạng là của NetworkManager, Bluetooth của BlueZ, âm thanh của PipeWire và WirePlumber.
2. **Mỗi thiết lập có một chỗ lưu.** Mật khẩu Wi-Fi ở NetworkManager, thiết bị đã ghép ở BlueZ, âm lượng ở WirePlumber. `hub.db` chỉ giữ những gì không ai khác
   giữ: bàn phím, chuột, tay cầm, màn hình.
3. **Chỉ hiện những gì đổi được.** Dịch vụ không có thì trang đó không có. Chạy lồng thì không có trang chuột hay độ phân giải.
4. **Không xen vào giữa tay cầm và game.** Không giữ tay cầm rồi phát lại qua một tay cầm ảo.
5. **Không thêm phím tắt, không thêm chữ giải thích trên màn hình.** Chọn giá trị từ danh sách (ADR-0085).

## 3. Môi trường thử

**Giai đoạn 0. Phải có trước mọi thứ khác**, vì không gì được chạy trên máy thật.

| Phần | Cách làm |
|---|---|
| `scripts/vm/vm.sh` | Tạo, bật, tắt máy ảo, chạy lệnh trong đó, chép file, chụp màn hình, bấm phím, và trả về trạng thái ban đầu |
| Hệ điều hành | Image Fedora Cloud 44 chính thức, kiểm bằng checksum. Không desktop, tự đăng nhập ở TTY1 (chỉ trong máy ảo) |
| `scripts/vm/build.sh` | Chạy `cargo` trong container có đủ header. Máy thật chỉ biên dịch và không bị cài thêm gì |
| `cargo test` | Biên dịch trong container, **chạy trong máy ảo**, vì có test khởi động tiến trình |
| Chạy lồng | Một compositor nhỏ (`labwc`) trong cùng máy ảo làm "desktop" |

Máy ảo nằm ở `target/vm`, không vào git. Mạng của nó là mạng riêng của QEMU, không chia sẻ thư mục nào với máy thật; nội dung để thử được chép vào.

Phần cứng giả:

| Cần | Dùng | |
|---|---|---|
| Màn hình | virtio-gpu, hai đầu ra | Không có 3D, nên vẽ bằng CPU |
| Cắm rút màn hình | `vkms` qua configfs | Kernel có `vkms`; **chưa kiểm chứng** việc cắm rút bằng cách này |
| Bàn phím, chuột | virtio, bấm qua QMP | |
| Tay cầm | `uinput`, bằng `python3-evdev` | |
| Hai card âm thanh | Intel HDA, và một card USB cắm rút được | |
| Wi-Fi | `mac80211_hwsim` và `hostapd` | Cần gói `kernel-modules-internal` |
| Bluetooth | `hci_vhci` và `btvirt` | Fedora không đóng gói `btvirt`, phải dựng từ mã nguồn BlueZ |

- [x] 0.1 Hai script, và container để biên dịch
- [x] 0.2 Bản hiện tại của `own-capture` chạy lồng trong máy ảo: Hub, một game toàn màn hình và decorated, một video, quay màn hình
- [x] 0.3 Ghi lại số đo gốc của bản đó: số khung bị rớt, thời gian chờ của một nửa số khung. Các giai đoạn sau so với số này
- [x] 0.4 Mọi test chạy qua trong máy ảo

**Xong khi** một lệnh tạo được máy ảo từ đầu, và lệnh khác đưa nó về trạng thái ban đầu.

## 4. Các giai đoạn

| | Giai đoạn | Cần có trước | ADR |
|---|---|---|---|
| 0 | Máy ảo để thử (mục 3) | | |
| 1 | Ra màn hình trực tiếp | 0 | 0092 |
| 2 | Input | 1 | 0093 |
| 3 | Audio | 0 | 0094 |
| 4 | `hub-netmgr`: mạng và Bluetooth | 0 | 0095 |
| 5 | Display | 1 | 0096 |
| 6 | Tắt máy, khởi động lại, về dòng lệnh | 1 | 0097 |

Mỗi giai đoạn là một nhánh, nhánh sau dựa trên nhánh trước: `own-capture`, `session-0-vm`, `session-1-direct`, `session-2-input`, ... Không merge gì vào `main`.

### Giai đoạn 1: ra màn hình trực tiếp

**Người dùng thấy:** ở TTY, gõ `credenza` và thấy Home. Ctrl+Alt+F2 sang TTY khác, Ctrl+Alt+F1 quay lại, game vẫn còn.

**Khác với bản trước của kế hoạch:** trước đây giai đoạn này là bản thử để bỏ đi. Nay code được giữ, vì giai đoạn 2, 5 và 6 đều cần nó để thử. Bước 1.1 không đổi hành vi, nên
nếu 1.2 cho kết quả xấu thì vẫn dừng được mà không mất gì.

**Cách làm**

- [x] 1.1 `hub-compositor/src/backend.rs`: gom khoảng 25 chỗ gọi thẳng cửa sổ winit (trong `capture`, `draw`, `input`, `lock`, `main`, `screen`) sau một
  `enum Backend { Window, Direct }`. Hành vi không đổi, là một commit riêng
- [x] 1.2 `hub-compositor/src/direct.rs`, bật bằng `--direct`:

  | Việc | Bằng gì của smithay 0.7.1 |
  |---|---|
  | Quyền dùng card và phím chuột | `LibSeatSession` |
  | Vẽ | `GlesRenderer` trên GBM |
  | Đưa ra màn hình | `GbmBufferedSurface`: xin một khung, vẽ, xếp hàng, chờ vblank. Giống cách vẽ ra cửa sổ hiện nay. `DrmOutputManager` nhiều hơn mức cần, vì chỉ một màn hình có hình |
  | Bàn phím, chuột | `LibinputInputBackend` |
  | Cắm rút màn hình | `UdevBackend` |

- [x] 1.3 Con trỏ chuột: không còn desktop vẽ hộ, nên compositor tự vẽ một mũi tên. Chuột chỉ báo đi bao xa, nên compositor tự giữ vị trí
- [x] 1.4 Ctrl+Alt+F1 đến F12, và dừng vẽ, dừng nghe khi TTY khác đang hiện
- [x] 1.5 Hub: `own_screen.rs` nhận ra không có desktop và báo compositor chạy trực tiếp. Khi compositor không mở được, in lỗi ra dòng lệnh thay vì thử mở qua desktop. Bỏ bước
  "để desktop hiển thị" khi trình phát không hiện được
- [x] 1.6 Không có màn hình nào thì chương trình vẫn chạy tiếp, theo nhịp 60 Hz

**Phải trả lời được trong giai đoạn này**

| Câu hỏi | Nếu không được |
|---|---|
| Có vẽ được vào bộ nhớ của màn hình bằng CPU không? | Vẽ vào một ảnh, rồi chép sang bộ đệm thường của DRM |
| libseat có cho phép khi compositor chạy trong unit của systemd, ngoài phiên đăng nhập không? | Khi chạy trực tiếp, compositor là tiến trình con bình thường của Hub |
| Vẽ bằng CPU có đủ nhanh cho Hub không? | Dùng hình nền tĩnh thay cho shader khi không có 3D |

**Thử:** Hub, bốn loại nội dung và overlay, mỗi loại ở **toàn màn hình và decorated**; quay màn hình; chuyển TTY 20 lần khi đang chơi; game giữ chuột; chạy lồng vẫn như số đo gốc.

**Xong khi** các mục trên đúng, và khung bị rớt không nhiều hơn khi chạy lồng trong cùng máy ảo.

**Kết quả (2026-12-29, nhánh `session-1-direct`):** cả ba câu hỏi đều trả lời được theo cách đầu tiên: vẽ thẳng vào GBM bằng CPU được, libseat cho phép compositor nằm trong unit
của systemd, và Hub đủ nhanh. Khung rớt: 0, trừ một hai khung trong vài lần chạy video decorated. Khác với kế hoạch:

- Thoát Hub thì thứ đang chơi cũng kết thúc. Trên desktop nó vẫn sống như cũ, nhưng ở đây nó giữ mất màn hình
- Runtime của Flatpak không có libseat và libinput, nên phần chạy trực tiếp là một feature mà Flatpak bỏ ra. Chưa dựng thử file Flatpak, chỉ mới dựng compositor không có feature đó
- Hình chuyển động của nhạc khi vẽ bằng CPU chỉ được 25 đến 38 khung mỗi giây, trong cửa sổ là 53. Lý do và cách đã thử ở ADR-0092

### Giai đoạn 2: input

**Hiện có:** `hub-input` đọc tay cầm qua SDL3, gán lại nút, phím theo từng máy console (ADR-0033, ADR-0051). Bàn phím trong compositor luôn theo mặc định của XKB.

**Người dùng thấy:** mục *Gamepads* trong Settings thành *Input*:

| Trang | Thiết lập | Giá trị | Khi nào có |
|---|---|---|---|
| Keyboard | Layout | Theo hệ thống, hoặc một trong 99 bố cục và các biến thể | Luôn |
| | Repeat delay | 200 đến 1000 ms | Luôn |
| | Repeat rate | 10 đến 60 lần một giây | Luôn |
| Mouse | Speed | 11 nấc | Trực tiếp |
| | Acceleration | Bật, tắt | Trực tiếp |
| | Scroll speed | 5 nấc | Trực tiếp |
| | Natural scrolling | Bật, tắt | Trực tiếp |
| | Left-handed | Bật, tắt | Trực tiếp |
| Gamepads | Các tay cầm, gán nút | Như hiện nay | Có tay cầm |
| | Dead zone | 0 đến 40 %, cho từng kiểu tay cầm | Có tay cầm |
| | Vibration | Tắt, nhẹ, vừa, mạnh | Có tay cầm |
| | Battery | Chỉ xem | Tay cầm có báo |

Mỗi lúc một bố cục, đổi trong Settings. Không có phím chuyển bố cục, vì đó là thêm một phím tắt.

**Cách làm**

- [x] 2.1 `hub-core`: `KeyboardSettings`, `MouseSettings`, `GamepadSettings`; các trang ở `settings/input.rs`, `settings/keyboard.rs`, `settings/mouse.rs`; thêm vào
  `Preferences` và `SettingsRequest`; chữ ở `language/en.rs`
- [x] 2.2 `hub-store` lưu; `config.rs` có tên cho từng cái (`keyboard.layout`, `mouse.speed`, ...) để dùng từ dòng lệnh (ADR-0069)
- [x] 2.3 Danh sách bố cục đọc từ `evdev.xml` của `xkeyboard-config`. "Theo hệ thống" đọc `X11Layout` của `org.freedesktop.locale1`; đọc không cần quyền
- [x] 2.4 `hub-pipe`: `Asked::Keyboard { layout, variant, delay, rate }` và `Asked::Mouse { speed, accelerates, scroll, natural, left_handed }`, gửi khi mở và mỗi lần đổi
- [x] 2.5 `hub-compositor`: `set_xkb_config` và `change_repeat_info` của smithay cho bàn phím; cấu hình thiết bị của libinput cho chuột, cả chuột cắm sau
- [x] 2.6 `hub-input`: vùng chết khi Hub đọc cần, mức pin qua SDL
- [x] 2.7 Báo cho trình phát lúc khởi động: RetroArch trước, rồi các emulator mà Hub cài nếu chúng có thiết lập tương ứng. Phải xem tên tuỳ chọn trong đúng phiên bản RetroArch của Hub

**Giới hạn:** game PC tự đọc tay cầm, nên không theo vùng chết và mức rung này. Ghi trong tài liệu, không ghi trên màn hình.

**Thử:** gõ bằng bố cục Mỹ, Pháp và Đức vào ô tìm kiếm, một game và trình duyệt trong overlay; hai chuột, một cắm sau; tay cầm ảo có cần bị lệch 15 %; mọi thứ còn nguyên sau khi mở lại.

**Xong khi** đổi thiết lập có tác dụng ngay ở Hub, trình phát và overlay. Vùng chết và mức rung có tác dụng từ lần mở game sau.

**Kết quả** (2026-12-29, chỉ trong máy ảo; ADR-0093): xong 2.1 đến 2.7.

- `azy` gõ bằng bố cục Mỹ, Pháp, Đức ra `azy`, `qwy`, `ayz` ở ô tìm kiếm, trong một chương trình đang chơi, và trong trình duyệt mở từ overlay. Đổi có tác dụng ngay, cả toàn màn hình và decorated, trực tiếp và lồng.
- Chuột cắm sau nhận đúng thiết lập. Tốc độ từ 0,17 đến 1,83 lần. Mức chậm nhất của libinput làm con trỏ đứng im, nên không dùng tới.
- Cần lệch 15 %: game nhận 14 % khi không có vùng chết và 0 % khi có; đẩy hết cỡ vẫn là 100 %.
- Rung: RetroArch gửi cho SDL gấp đôi mức mà SDL hiểu, nên vừa và mạnh từng như nhau. Hub ghi một nửa, và bốn mức giờ là 0, 34, 64 và 100 %.
- Khác kế hoạch: vùng chết không cần khi Hub đọc cần, vì Hub chỉ nghe cần bị đẩy quá 60 %. Các emulator khác không được báo vùng chết và mức rung, vì Hub chỉ viết cấu hình đầu tiên của chúng.
- Chưa thử: chuột, touchpad và tay cầm thật, và vì thế mức pin.

### Giai đoạn 3: audio

**Hiện có:** *Settings › Sound* có âm lượng của giao diện, nhạc nền, và một thiết bị cho mọi âm thanh (ADR-0046). Danh sách thiết bị lấy bằng cách chạy `music-player devices`.

**Vấn đề chính:** PipeWire chỉ có thiết bị phát cho cấu hình (profile) đang bật của mỗi card. Trên máy phát triển, HDMI nằm ở một profile khác, nên người cắm TV không thấy TV để chọn.

**Người dùng thấy** trong *Sound*, trên những gì đang có:

| Thiết lập | Giá trị |
|---|---|
| Volume | 0 đến 100 %, của thiết bị đang phát |
| Mute | Bật, tắt |
| Output | **Mọi nơi phát được tiếng**, kể cả HDMI vừa cắm và tai nghe Bluetooth. Chọn một nơi thì Hub tự đổi profile |
| Microphone | Thiết bị, và âm lượng |

**Cách làm**

- [x] 3.1 Kiểm tra trước: từ một Flatpak chỉ có quyền `pulseaudio`, đổi được âm lượng, thiết bị mặc định và profile không? Nếu không, các mục đó không hiện trong Flatpak
- [x] 3.2 `hub-audio/src/system.rs`: nói chuyện với `pipewire-pulse` bằng `libpulse`, trên một luồng riêng. Có thiết bị, card, profile, cổng, âm lượng, và báo khi có thay đổi.
  *Vì sao không dùng thẳng PipeWire:* Flatpak hiện chỉ có quyền `pulseaudio`
- [x] 3.3 Hàm thuần: từ card, profile và cổng ra danh sách "nơi phát được tiếng", và từ một nơi ra profile cần bật. Test bằng dữ liệu ghi lại từ máy có HDMI
- [x] 3.4 Trang và yêu cầu ở `hub-core`; `config.rs` có `sound.volume`, `sound.mute`, `sound.microphone`
- [x] 3.5 Bỏ `hub-desktop/src/outputs.rs`. Lệnh `music-player devices` vẫn còn cho người dùng riêng chương trình đó
- [x] 3.6 **Lồng:** như ADR-0046, chỉ báo cho trình phát và không đổi thiết bị mặc định của desktop. **Trực tiếp:** đặt thiết bị mặc định của hệ thống, để chương trình nào cũng theo
- [x] 3.7 Mất thiết bị khi đang phát thì chuyển sang thiết bị khác, và về lại khi nó có trở lại

**Thử:** hai card trong máy ảo; rút card USB khi đang chơi game, nghe nhạc và xem video; đổi thiết bị khi đang chơi; video quay màn hình có tiếng của thiết bị mới.

**Xong khi** chọn thiết bị khác, và game đang chơi phát tiếng ra đó mà không phải mở lại. HDMI thật không thử được trong máy ảo, chỉ có test ở 3.3.

**Kết quả** (2026-12-29, chỉ trong máy ảo; ADR-0094): xong 3.1 đến 3.7.

- 3.1: Flatpak chỉ đọc được. Đổi âm lượng, profile hay thiết bị mặc định đều bị từ chối, nên trong Flatpak chỉ còn chọn trong những thiết bị đang có.
- Đang chơi game, xem phim, nghe nhạc thì đổi thiết bị, rút card USB rồi cắm lại: âm thanh đi theo, không phải mở lại, ở cả bốn cách chạy. Video quay được có tiếng của từng thiết bị, liền mạch.
- Nhạc tạm dừng khi rút thiết bị đang dùng. Đó là WirePlumber gửi lệnh qua MPRIS, giống điện thoại khi rút tai nghe, nên giữ nguyên.
- Trên desktop, Hub chỉ dời âm thanh của chính nó và trình phát. Chương trình khác và thiết bị mặc định của desktop không đổi. Micro cũng để desktop lo.
- Tìm ra khi thử: SDL kẹt lại ở thiết bị đã mất khi card đổi profile, nên Hub luôn mở đúng thiết bị mà nó biết.
- Chưa thử: HDMI, Bluetooth và micro thật. Micro của tai nghe Bluetooth không có trong danh sách, vì cần một profile nghe rất tệ.

### Giai đoạn 4: `hub-netmgr`

Crate mới, giữ mọi thứ nói qua D-Bus hệ thống (`zbus`, đã có trong bản dựng) với NetworkManager và BlueZ. Hai dịch vụ ở chung một crate vì dùng giống nhau: tìm, liệt kê, kết nối, quên.

**Người dùng thấy** hai mục mới trong Settings:

| Trang | Có gì |
|---|---|
| Network | Bật tắt Wi-Fi; mạng dây đang nối hay không; các mạng Wi-Fi theo độ mạnh, mạng đang dùng ở đầu; mạng ẩn |
| Một mạng | Kết nối, ngắt, quên; tự kết nối; địa chỉ tự động hoặc tự đặt (địa chỉ, gateway, DNS) |
| Nhập mật khẩu | Trang gõ chữ sẵn có, chữ được che |
| Bluetooth | Bật tắt; thiết bị đã ghép; thiết bị tìm thấy khi trang đang mở |
| Một thiết bị | Ghép hoặc kết nối, ngắt, quên; mức pin |
| Khi ghép | Câu hỏi có mã số để so, hoặc mã phải gõ trên bàn phím Bluetooth |

**Cấu trúc**

| File | Việc |
|---|---|
| `lib.rs` | `Connections::open(tell)`: một luồng riêng. Hub gửi yêu cầu, nhận lại toàn bộ trạng thái mỗi khi có thay đổi, như `hub-installer` |
| `network.rs` | NetworkManager: thiết bị, điểm truy cập, mạng đã lưu, kết nối |
| `bluetooth.rs` | BlueZ: bộ điều khiển, thiết bị, tìm |
| `agent.rs` | Trả lời BlueZ khi ghép |

Kiểu dữ liệu và trang ở `hub-core` (`network.rs`, `bluetooth.rs`, `settings/network.rs`, `settings/bluetooth.rs`). Chưa làm trait, vì chỉ có một cài đặt.

**Cách làm**

- [x] 4.1 Đọc trạng thái mạng, và trang chỉ để xem
- [x] 4.2 Kết nối, ngắt, quên, mạng mở và WPA2/WPA3 có mật khẩu, mạng ẩn. Mạng 802.1X có trong danh sách nhưng không chọn được
- [x] 4.3 **Quyền:** trên Fedora 44, người dùng ở phiên đang hoạt động được quét, bật tắt Wi-Fi, kết nối, và sửa mạng *của riêng mình*. Lưu mạng cho mọi người dùng cần mật khẩu
  admin. Vì vậy mạng do Hub tạo có `connection.permissions` là người dùng hiện tại. Mới đọc trong chính sách, phải thử
- [x] 4.4 Địa chỉ tự đặt. Nếu kết nối không được, Hub tự đặt lại như cũ. Không dùng checkpoint của NetworkManager, vì cần quyền admin
- [x] 4.5 Mạng cần đăng nhập trên web: NetworkManager báo `portal`, Hub hỏi và mở trình duyệt của mình (ADR-0083)
- [x] 4.6 Bluetooth: bật tắt, tìm, ghép, kết nối, quên
- [x] 4.7 Chỉ tìm mạng và thiết bị khi trang đang mở, vì việc đó làm chậm mạng đang dùng
- [x] 4.8 Flatpak: thêm `--system-talk-name` cho hai dịch vụ. Không có quyền thì hai mục không hiện

Mật khẩu dùng kiểu `Secret` đã có: không vào log, không vào `hub.db`, không có trong `config`.

**Thử:** D-Bus giả (`python3-dbusmock`) cho test tự động; trong máy ảo có mạng mở, WPA2, WPA3, mạng ẩn, sai mật khẩu, mất sóng giữa chừng, địa chỉ đặt sai; ghép, ngắt và quên một thiết bị
Bluetooth ảo. **Không bao giờ thử trên mạng của máy phát triển.**

**Xong khi** máy ảo chưa có mạng vào được Wi-Fi có mật khẩu chỉ bằng tay cầm ảo, và ghép được một thiết bị Bluetooth ảo.

**Kết quả** (2026-12-29, chỉ trong máy ảo; ADR-0095): xong 4.1 đến 4.8.

- Vào được mạng WPA3 có mật khẩu gồm chữ hoa, dấu cách và ký hiệu, và ghép một điện thoại ảo có so mã, chỉ bằng tay cầm. Bàn phím trên màn hình có thêm một lớp ký hiệu cho việc này.
- 4.3: đúng như đã đọc. Người dùng ở phiên đang hoạt động không cần mật khẩu admin. Qua SSH thì bị từ chối.
- 4.4: NetworkManager báo "đã kết nối" cả khi gateway sai, nên Hub tự gọi gateway, không thấy trả lời thì đặt lại như cũ sau khoảng 10 giây.
- 4.5: chỉ biết có trang đăng nhập khi NetworkManager được cấu hình để kiểm tra (Fedora để phần này trong một gói riêng).
- 4.8: trong sandbox của Flatpak, cả mạng, Bluetooth và công tắc rfkill đều dùng được. Đã thử bằng một chương trình nhỏ chứa `hub-netmgr`, chưa dựng cả file Flatpak.
- Tìm ra khi thử: BlueZ chờ mãi một thiết bị đã tắt, nên Hub thôi sau 30 giây; BlueZ khởi động lại thì quên agent, và sẽ ghép mà không so mã, nên Hub đăng ký lại trước mỗi lần ghép.
- Khác kế hoạch: `network.rs` và `bluetooth.rs` thành thư mục. Test tự động dùng dữ liệu viết tay theo những gì hai dịch vụ thật trả lời, không dùng `python3-dbusmock`; phần nói chuyện với dịch vụ thật chỉ được thử bằng tay trong máy ảo.
- Chưa thử: card Wi-Fi, bộ Bluetooth và thiết bị thật.

### Giai đoạn 5: display

Chỉ compositor chạm được vào màn hình, nên phần thực thi nằm ở `hub-compositor`. `hub-display` là cửa sổ Slint và theme, không phải chỗ cho phần này.

**Người dùng thấy** mục *Display* trong Settings:

| Thiết lập | Giá trị | Trực tiếp | Lồng |
|---|---|---|---|
| Display | Các màn hình đang cắm, bằng tên của chúng | Có | Có: Hub toàn màn hình ở đâu |
| Resolution | Những gì màn hình đó có | Có | Không |
| Refresh rate | Những gì có ở độ phân giải đó | Có | Không |

- Một màn hình có hình, các màn hình khác tắt.
- **Mặc định:** màn hình ngoài nếu có, với chế độ mà nó ưu tiên.
- Hub nhớ màn hình đã chọn, và chế độ của từng màn hình. Màn hình được nhận ra bằng hãng, mẫu và số sê-ri trong EDID; thiếu thì dùng tên cổng.
- Đổi xong, Hub hỏi có giữ không. **Không trả lời trong 15 giây thì về như cũ.** Compositor tự đếm, để vẫn đúng khi Hub không trả lời được.

**Cách làm**

- [x] 5.1 `hub-core/src/display.rs`: hàm thuần chọn màn hình và chế độ từ những gì đang cắm và những gì đã nhớ. Test mọi dòng của bảng bên dưới
- [x] 5.2 `hub-pipe`: `Said::Displays` (màn hình, tên, các chế độ, cái đang dùng), `Asked::Display { display, mode, trial }`, `Asked::KeepDisplay`
- [x] 5.3 `hub-compositor`: đọc EDID và chế độ; đổi chế độ, đổi màn hình; đếm 15 giây
- [x] 5.4 Hub gửi lựa chọn trước khi compositor bật màn hình lần đầu, để hình không nháy hai lần. Không có gì được gửi trong nửa giây thì dùng mặc định
- [x] 5.5 Trang ở `hub-core`, lưu ở `hub-store`, tên trong `config.rs`
- [x] 5.6 Chạy lồng: chọn màn hình cho cửa sổ toàn màn hình

| Chuyện xảy ra | Kết quả mong muốn |
|---|---|
| Rút màn hình đang dùng khi đang chơi | Game sang màn hình còn lại, đúng kích thước mới |
| Rút màn hình cuối cùng | Mọi thứ vẫn sống, hiện lại khi cắm vào |
| Mở Credenza khi chưa cắm màn hình | Vẫn mở, có hình khi cắm |
| Cắm lại màn hình đã chọn | Hình về lại đó, đúng chế độ đã nhớ |
| Màn hình không nhận chế độ đã nhớ | Dùng chế độ nó ưu tiên |
| Đang quay màn hình mà đổi độ phân giải | Video đang quay được đóng đúng cách và xem được; không quay tiếp |

**Thử:** mọi dòng trên, với Hub, game toàn màn hình, game decorated và video.

**Xong khi** mọi dòng đúng, và cắm rút 20 lần liền không mất game.

**Kết quả** (2026-12-29, chỉ trong máy ảo; ADR-0096): xong 5.1 đến 5.6, mọi dòng của bảng đều đúng. Cắm rút đã thử với game và phim, cả hai kiểu hiển thị; đổi độ phân giải khi đang quay chỉ thử với game decorated.

- Máy ảo có hai màn hình, QEMU tự cắm và rút (`vm.sh plug`, `vm.sh pull`), nên kernel thấy như rút cáp thật. Cắm rút 20 lần liền khi đang chơi: game, Hub và compositor vẫn là các tiến trình cũ.
- Khác kế hoạch ở 5.1: hàm chọn màn hình nằm ở `hub-compositor`, vì compositor phải chọn được cả khi Hub bận hoặc đã chết. Hub chỉ gửi tất cả những gì đã nhớ.
- Khác kế hoạch ở 5.2: không có `KeepDisplay`. Giữ lại là gửi cùng lựa chọn mà không có `trial`.
- Nhiều màn hình không có số sê-ri. Khi đó cổng là một phần của tên, để phân biệt được hai màn giống nhau.
- Tìm ra và đã sửa khi thử: compositor sập khi cửa sổ sang màn hình khác của desktop; overlay sai cỡ khi đổi độ phân giải; phim để lại rác ở viền sau khi đổi cỡ.
- Chạy lồng đã thử với `mutter` của GNOME. `labwc` bỏ qua yêu cầu đổi màn của cửa sổ đã toàn màn hình.
- Bộ thử chung (game và phim, trực tiếp và lồng, toàn màn hình và decorated, có quay): không rớt khung nào, cả 8 video xem được và có tiếng.
- Chưa thử: màn hình thật, màn hình có số sê-ri (chỉ có trong test), chế độ bị card từ chối, tivi thức dậy chậm. Các cổng nối vào card đồ họa thứ hai của laptop chưa dùng được.

**Sau đó: HDR.** smithay 0.7.1 không có gì cho HDR, nên phải tự làm từ màu của khung hình đến thuộc tính DRM. Có kế hoạch riêng khi đến lượt; máy ảo không thử được phần này.

### Giai đoạn 6: tắt máy, khởi động lại, về dòng lệnh

**Người dùng thấy:** câu hỏi khi thoát Hub đã có sẵn. Khi chạy trực tiếp, nó có thêm lựa chọn:

| Lựa chọn | Chuyện xảy ra |
|---|---|
| Quit | Đóng giao diện, về dòng lệnh |
| Restart computer | Khởi động lại máy |
| Turn off computer | Tắt máy |

Chạy lồng thì câu hỏi như hiện nay, vì tắt máy là việc của desktop. Không có trang mới và không có phím tắt mới.

**Cách làm**

- [x] 6.1 `hub-core`: hai lựa chọn thêm ở câu hỏi khi thoát, chỉ khi hệ thống cho phép (`CanPowerOff`, `CanReboot`)
- [x] 6.2 `hub-desktop/src/power.rs`: `PowerOff` và `Reboot` của logind qua D-Bus. Trước đó đóng những gì đang chạy và ghi xong `hub.db`, như khi thoát
- [x] 6.3 Logind từ chối, chẳng hạn vì có người khác đang đăng nhập: báo lỗi và ở lại Hub
- [x] 6.4 Về dòng lệnh: compositor trả lại chế độ màn hình, bàn phím và TTY. Log không in đè lên dòng lệnh
- [x] 6.5 Compositor hoặc Hub bị `kill -9`: TTY phải dùng lại được mà không cần khởi động lại máy

**Thử:** tắt và khởi động lại từ Home và khi nhạc đang phát nền; tiến độ và save còn nguyên ở lần bật sau; thoát rồi chạy lại 20 lần; `kill -9` từng chương trình khi đang chơi, rồi gõ
được ở dòng lệnh.

**Xong khi** cả kịch bản ở mục 1 chạy liền một mạch trong máy ảo.

**Kết quả** (2026-12-29, chỉ trong máy ảo; ADR-0097): xong 6.1 đến 6.5, và cả kịch bản ở mục 1 chạy liền một mạch trong một phiên.

- Câu hỏi có thêm hai lựa chọn; *Leave* giữ tên cũ thay vì *Quit*.
- Thứ tự khác với 6.2: Hub hỏi logind trước, giữ một khoá trì hoãn, rồi mới đóng mọi thứ. Đóng trước mà bị từ chối thì không còn Hub để ở lại nữa.
- 6.4: màn hình, bàn phím và TTY tự về như cũ. Chỉ có log in đè lên dòng lệnh, nên khi chạy trực tiếp log vào journal.
- 6.5: `kill -9` Hub, compositor, hoặc tất cả cùng lúc khi đang chơi: dòng lệnh gõ được ngay. Mở rồi thoát 20 lần đều sạch.
- Thử thêm: nhấn nút nguồn của máy khi đang chơi, game vẫn được lưu. Xem dở phim rồi tắt máy, bật lại thì phim chạy tiếp từ chỗ cũ.
- Lỗi tìm thấy khi thử và đã sửa: desktop biến mất thì compositor không nhận ra, phim vẫn phát tiếng mà không ai thấy. Giờ compositor dừng theo.
- Kiểm tra chung: 854 test đều qua. Không rớt khung nào khi vừa chơi vừa quay. Khung giữa vẽ trong 3,2 ms (game toàn màn hình), 4,7 ms (game trang trí), 5,9 ms (phim toàn màn hình) và 11,8 ms (phim trang trí) khi chạy trực tiếp, ngang với sau giai đoạn 5.
- Chưa thử: máy thật, và khi có người khác đang đăng nhập (chỉ thử một chương trình khác chặn việc tắt máy).

### Điều kiện chung của mọi giai đoạn

- [x] `cargo fmt`, `clippy -D warnings` và `cargo test` sạch
- [x] Đã thử trong máy ảo, **cả toàn màn hình và decorated**, trực tiếp và lồng
- [x] Quay màn hình vẫn lấy từ compositor, không qua ScreenCast, đủ khung và tiếng
- [x] Khung bị rớt và thời gian chờ không xấu hơn số đo gốc
- [x] Có ADR, tài liệu đã sửa, và ghi rõ phần nào chưa thử

## 5. Luật và tài liệu phải đổi

Người duy trì đã chấp nhận đổi luật. Câu chữ cụ thể, đưa vào cùng giai đoạn 1:

| Chỗ | Đổi thành |
|---|---|
| `AGENT.md`, luật 1 | Vẫn là launcher: không phát nội dung. Thêm: *Without a desktop, Hub is the session of the machine. It sets up keyboard, mouse, gamepads, sound, network, Bluetooth and the display through the services of the system, and can turn the machine off. It is no desktop: everything beyond that needs explicit human approval.* |
| `AGENT.md`, luật 5 | Compositor hiện hình trong một cửa sổ của desktop, **hoặc thẳng ra màn hình** |
| `AGENT.md`, *Verify before reporting* | Chạy thử chỉ trong máy ảo của `scripts/vm` |
| `AGENT.md`, bảng công nghệ | Thêm libseat, libinput, GBM; `libpulse`; `hub-netmgr` |
| ADR-0012 | Ghi chú: phiên làm việc không có desktop, xem ADR-0092 |
| ADR-0043 | Flatpak vẫn là bản cho desktop. Phiên không desktop chạy từ bản dựng trên Fedora, chưa có gói |
| ADR-0046 | Chạy trực tiếp thì đặt thiết bị mặc định của hệ thống |
| `DEVELOPMENT.md`, mục 1 và 2 | Header cần thêm, cách dùng `scripts/vm` |
| `docs/PIPE.md` | Các message mới |
| `docs/COMMAND_LINE.md` | Các thiết lập mới |
| Mới: `docs/CONSOLE.md` | Chạy Credenza không có desktop: cần gì, bắt đầu thế nào, giới hạn |

## 6. Rủi ro

| Rủi ro | Cách giảm |
|---|---|
| Máy ảo không cho thấy lỗi của phần cứng thật: driver Intel và AMD, HDMI, Bluetooth, tốc độ | Không báo là chạy được trên máy thật. Mỗi ADR ghi phần chưa thử |
| Vẽ bằng CPU chậm, số đo không nói lên máy thật | Chỉ so hai cách chạy trong cùng máy ảo |
| Màn hình đen và không có đường ra | Tự về như cũ sau 15 giây, Ctrl+Alt+F2 sang TTY khác, `kill -9` vẫn trả lại TTY |
| Compositor hỏng thì mất cả Hub và game | Về dòng lệnh, chạy lại được ngay. RetroArch đi tiếp từ lần lưu gần nhất |
| Hai cách chạy dần khác nhau | Chỉ `Backend` khác nhau, và mỗi giai đoạn thử cả hai |
| Phụ thuộc mới làm khó việc dựng Flatpak | Kiểm tra dựng Flatpak ở giai đoạn 1, 3 và 4 |
| Credenza dần thành một desktop | Luật 1 mới: thêm gì ngoài kế hoạch đều phải duyệt |

## 7. Đã quyết định

1. Code của giai đoạn 1 được giữ
2. Mỗi lúc một bố cục bàn phím, không có phím chuyển
3. Các giai đoạn dựa trên `own-capture`, và chưa merge vào `main`
