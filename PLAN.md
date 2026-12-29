# Kế hoạch: từ một cửa sổ trong desktop thành phiên làm việc của máy

Đích đến là [issue #2](https://github.com/zen8labs/Credenza/issues/2): bật một máy Linux không có desktop, và thấy Home của Credenza.
Khi đó không còn GNOME lo bàn phím, mạng, màn hình và âm thanh. Kế hoạch này đưa bốn phần đó vào Credenza trước, rồi mới bỏ desktop đi.

Viết ngày 2026-12-29, trên nhánh `own-capture`. Được duyệt cùng ngày, với phạm vi ở mục 6. Mỗi giai đoạn có ADR riêng trong
[`DEVELOPMENT.md`](./DEVELOPMENT.md) khi bắt đầu; xong thì xoá phần đó ở đây.

**Xong nghĩa là:** trong một máy ảo Fedora không cài desktop, người dùng đăng nhập ở dòng lệnh, chạy `credenza`, vào mạng Wi-Fi, chọn màn hình và loa, ghép
một thiết bị Bluetooth, chơi một game ở chế độ toàn màn hình và decorated, rồi tắt máy, hoặc thoát Credenza và về lại dòng lệnh.

**Mọi lần chạy thử đều ở trong máy ảo QEMU/KVM, không bao giờ trên máy thật.** Máy phát triển chỉ biên dịch, trong một container, và không bị cài thêm gì.

## 1. Mô hình

`hub-compositor` vẫn là **một chương trình và compositor duy nhất** (ADR-0091), nhưng có hai cách ra màn hình:

| | **Lồng** (hiện nay) | **Trực tiếp** (đích đến) |
|---|---|---|
| Hình ra đâu | Một cửa sổ của desktop (winit) | Thẳng ra màn hình (DRM/KMS) |
| Bàn phím, chuột đến từ | Desktop | libinput |
| Ai quản lý màn hình, tốc độ chuột | Desktop | Credenza |
| Ai quản lý mạng, Bluetooth, âm thanh | Dịch vụ của hệ thống | Vẫn các dịch vụ đó |

Từ đó có bốn quy tắc cho mọi phần bên dưới:

1. **Credenza điều khiển, không làm lại.** Mạng là của NetworkManager, Bluetooth của BlueZ, âm thanh của PipeWire và WirePlumber.
2. **Mỗi thiết lập có một chỗ lưu.** Mật khẩu Wi-Fi ở NetworkManager, thiết bị đã ghép ở BlueZ, âm lượng ở WirePlumber. Cơ sở dữ liệu của Hub
   chỉ giữ những gì không ai khác giữ: bàn phím, chuột, tay cầm, cách xếp màn hình.
3. **Chỉ hiện những gì đổi được.** Dịch vụ không có thì trang đó không có. Chạy lồng thì không có trang chỉnh chuột hay độ phân giải.
4. **Không xen vào giữa tay cầm và game.** Hub không giữ tay cầm rồi phát lại qua một tay cầm ảo; cách đó đã bị loại.

## 2. Thứ tự

| | Giai đoạn | Cần có trước | Dùng được ngay khi chạy lồng |
|---|---|---|---|
| 0 | Dựng máy ảo để thử, và thử `own-capture` trong đó | | Có |
| 1 | Bản thử DRM nhỏ, để bỏ đi | 0 | Không |
| 2 | Input: bàn phím, chuột, tay cầm | 0 | Phần lớn |
| 3 | Audio | 0 | Có |
| 4 | `hub-netmgr`: mạng và Bluetooth | 0 | Có |
| 5 | Display và đường ra trực tiếp | 1 | Chỉ phần chọn màn hình |
| 6 | Tắt máy, khởi động lại, về dòng lệnh | 5 | Không |

Bản thử DRM đứng sớm vì đó là chỗ rủi ro nhất và quyết định cách mô tả màn hình ở giai đoạn 5. Giai đoạn 2, 3 và 4 không phụ thuộc nhau,
và có ích cho người dùng desktop kể cả khi bước cuối bị hoãn.

## 3. Các giai đoạn

### Giai đoạn 1: bản thử DRM

Một nhánh riêng, không merge. Mục đích là trả lời câu hỏi, không phải viết code để giữ.

- `hub-compositor --direct` mở màn hình bằng `DrmOutputManager` của smithay, quyền thiết bị qua libseat, bàn phím và chuột qua libinput.
- Hub và một game RetroArch, toàn màn hình và decorated, trong máy ảo (virtio-gpu, vẽ bằng CPU), ở một TTY.

Cần biết sau bước này:

- **Compositor có giữ được phiên không khi chạy trong một unit của systemd?** `hub-supervisor` chạy chương trình trong unit của người dùng, nằm
  ngoài phiên đăng nhập. Nếu libseat từ chối, compositor phải là tiến trình con bình thường khi chạy trực tiếp.
- **Vẽ bằng CPU có đủ dùng không?** Chỉ nhắm đồ hoạ tích hợp và vẽ bằng CPU; card rời và máy hai card chưa làm.
- **Độ trễ và khung bị rớt** so với chạy lồng trong cùng máy ảo, bằng cùng một game. Số đo này chỉ để so hai cách chạy, không nói lên tốc độ trên máy thật.

### Giai đoạn 2: input

**Hiện có:** `hub-input` đọc tay cầm qua SDL3, gán lại nút, phím theo từng máy console (ADR-0033, ADR-0051). Bàn phím trong compositor luôn theo
mặc định của XKB, không có bộ gõ. Tốc độ chuột do desktop quyết định.

**Người dùng thấy:** mục *Gamepads* trong Settings thành *Input*, có ba trang:

| Trang | Thiết lập | Khi nào có |
|---|---|---|
| Keyboard | Bố cục (một hoặc nhiều), tốc độ lặp phím, độ trễ lặp | Luôn |
| Mouse | Tốc độ, gia tốc, đảo chiều cuộn, tốc độ cuộn, thuận tay trái | Chỉ khi chạy trực tiếp |
| Gamepads | Đang có, cộng: vùng chết của cần, rung, thứ tự người chơi, mức pin | Luôn |

**Cách làm**

- `hub-core`: các kiểu dữ liệu và trang (`settings/keyboard.rs`, `settings/mouse.rs`, mở rộng `settings/gamepads.rs`). `hub-store` lưu lại.
- `hub-pipe`: `Asked::Keyboard` và `Asked::Mouse`. Compositor dùng `set_xkb_config` và `change_repeat_info`, đều có sẵn trong smithay, nên đổi
  bố cục không cần khởi động lại.
- `hub-input` đọc pin và rung qua SDL, áp vùng chết cho Hub. Trình phát được báo qua cấu hình lúc khởi động: RetroArch và các emulator
  mà Hub cài. **Game PC tự đọc tay cầm nên không theo thiết lập này.**
- Danh sách bố cục đọc từ `evdev.xml` của `xkeyboard-config`.

**Kiểm tra:** gõ bằng từng bố cục vào ô tìm kiếm, một game và trình duyệt trong overlay; hai tay cầm ảo (uinput)
đổi thứ tự trong một game hai người, ở toàn màn hình và decorated.

**Xong khi** đổi bố cục có tác dụng ngay ở cả Hub, trình phát và overlay, và còn nguyên sau khi mở lại.

### Giai đoạn 3: audio

**Hiện có:** *Settings › Sound* có âm lượng của giao diện, nhạc nền, và một thiết bị cho mọi âm thanh (ADR-0046). Danh sách thiết bị lấy bằng cách
chạy `music-player devices`. Thiếu âm lượng của máy, micro, và cổng HDMI không ở trạng thái đang dùng.

**Vấn đề chính là HDMI.** PipeWire chỉ có thiết bị ra cho cấu hình (profile) đang bật của card. Trên máy phát triển, loa HDMI nằm trong một
profile khác, nên danh sách hiện nay không có nó. Người cắm TV sẽ không thấy TV để chọn.

**Người dùng thấy:** trong *Sound* có thêm âm lượng của máy, tắt tiếng, và micro. Danh sách thiết bị gồm **mọi nơi phát được tiếng**, kể cả TV vừa cắm;
chọn một nơi thì Hub tự đổi profile. Tai nghe Bluetooth cũng ở đây sau giai đoạn 4.

**Cách làm**

- Module mới `system` trong `hub-audio`, nói chuyện bằng giao thức PulseAudio (`libpulse`) với `pipewire-pulse`: thiết bị, card, profile, cổng,
  âm lượng và báo khi có thay đổi, tất cả ở một chỗ. *Vì sao không dùng thẳng PipeWire:* Flatpak hiện chỉ có quyền `pulseaudio`.
- Hub thôi hỏi `music-player` về thiết bị; `hub-desktop/src/outputs.rs` bỏ đi. Lệnh `music-player devices` vẫn còn cho người dùng riêng nó.
- **Chạy lồng:** giữ ADR-0046, chỉ báo cho trình phát và không đổi thiết bị mặc định của desktop. **Chạy trực tiếp:** đặt thiết bị mặc định của hệ thống,
  để chương trình nào cũng theo.
- Mất thiết bị giữa chừng (tắt TV, tai nghe hết pin) thì chuyển sang thiết bị khác, và về lại khi nó có trở lại.

**Chưa chắc:** PipeWire hạn chế quyền của chương trình Flatpak. Thử đổi âm lượng và profile từ trong Flatpak trước khi viết phần còn lại.

**Kiểm tra:** hai card âm thanh ảo của QEMU, cắm và rút một cái khi đang phát. HDMI thật không thử được trong máy ảo. Video quay màn hình vẫn phải có tiếng đúng
thiết bị sau khi đổi.

**Xong khi** chọn thiết bị khác, và game đang chơi phát tiếng ra đó mà không phải mở lại.

### Giai đoạn 4: `hub-netmgr`

Crate mới, giữ mọi thứ nói qua D-Bus hệ thống (`zbus`, đã có trong bản build) với NetworkManager và BlueZ. Hai dịch vụ ở chung một crate vì cách
dùng giống nhau: quét, danh sách, kết nối, quên. Tay cầm và tai nghe đều cần Bluetooth, nên không đặt nó trong `hub-input` hay `hub-audio`.

**Người dùng thấy**

| Trang | Có gì |
|---|---|
| Network | Bật tắt Wi-Fi, mạng dây, danh sách mạng với độ mạnh, nhập mật khẩu, mạng ẩn, quên mạng |
| Chi tiết một mạng | Tự kết nối, địa chỉ tự động hoặc tự đặt, DNS |
| Bluetooth | Bật tắt, thiết bị đã ghép, tìm và ghép, quên, mức pin |

**Cách làm**

- Một luồng riêng, như `hub-installer`: Hub gửi yêu cầu, nhận lại trạng thái đầy đủ mỗi khi có thay đổi. Kiểu dữ liệu ở `hub-core`. Chưa làm trait
  khi chỉ có một cài đặt.
- Chỉ quét khi trang đang mở, vì quét làm chậm mạng đang dùng để tải hoặc chơi.
- **Quyền:** đã xem chính sách trên Fedora 44. Người dùng ở phiên đang hoạt động được quét, bật tắt Wi-Fi, kết nối, và sửa mạng **của riêng mình**. Lưu mạng cho
  mọi người dùng thì cần mật khẩu admin. Vì vậy mạng do Hub tạo có `connection.permissions` là người dùng hiện tại.
- **Địa chỉ đặt sai làm mất mạng:** Hub giữ cấu hình cũ và tự đặt lại nếu không kết nối được. Không dùng checkpoint của NetworkManager, vì cần quyền admin.
- **Mạng cần đăng nhập** (khách sạn, quán cà phê): NetworkManager báo trạng thái `portal`, Hub mở trình duyệt của mình (ADR-0083).
- Mật khẩu dùng kiểu `Secret` đã có, không vào log và không vào cơ sở dữ liệu của Hub.
- Flatpak cần thêm quyền `--system-talk-name` cho hai dịch vụ. Không có quyền thì trang không hiện.

**Chưa làm:** VPN, Wi-Fi doanh nghiệp (802.1X), phát Wi-Fi, mạng di động, hệ thống không dùng NetworkManager.

**Kiểm tra:** D-Bus giả cho test tự động; Wi-Fi ảo (`mac80211_hwsim`) và bộ điều khiển Bluetooth ảo
(`btvirt`), trong máy ảo.

**Xong khi** máy chưa có mạng vào được Wi-Fi có mật khẩu chỉ bằng tay cầm, và ghép được một thiết bị Bluetooth ảo.

### Giai đoạn 5: display

Chỉ compositor chạm được vào màn hình, nên phần thực thi nằm ở `hub-compositor`. `hub-display` hiện là cửa sổ Slint và theme, không phải chỗ cho
phần này. Cách chọn và xếp màn hình là hàm thuần trong `hub-core`, để test mọi trường hợp mà không cần màn hình.

**5a. Tách đường ra.** Hiện có khoảng 25 chỗ trong sáu file của compositor gọi thẳng cửa sổ winit. Gom chúng sau một `Backend` có hai loại, `Window` và
`Direct`. Bước này không đổi hành vi, merge riêng, và đo lại độ trễ cùng khung bị rớt như ở ADR-0091.

**5b. Ba thiết lập:** màn hình nào, độ phân giải, tần số quét. Chỉ một màn hình có hình, các màn hình khác tắt.

- **Mặc định:** màn hình ngoài nếu có, với chế độ mà nó ưu tiên. Hub nhớ lựa chọn theo từng màn hình.
- Màn hình được nhận ra bằng hãng, mẫu và số sê-ri trong EDID; thiếu thì dùng tên cổng.
- Đổi chế độ thì hỏi giữ lại không, và **tự về như cũ sau 15 giây**, vì người dùng có thể không còn thấy gì.

Những trường hợp phải đúng:

| Chuyện xảy ra | Kết quả mong muốn |
|---|---|
| Rút màn hình đang dùng khi đang chơi | Game sang màn hình còn lại |
| Rút màn hình cuối cùng | Mọi thứ vẫn sống, hiện lại khi cắm vào |
| Bật máy khi chưa cắm màn hình | Vẫn khởi động, có hình khi cắm |
| Cắm lại màn hình đã chọn | Hình về lại đó, đúng chế độ đã nhớ |

**Chưa làm:** lặp lại hình, nội dung riêng cho màn hình thứ hai, xoay, tỉ lệ, overscan, VRR.

**Khi chạy lồng** chỉ có một thiết lập: Hub toàn màn hình ở màn hình nào.

**Giao tiếp:** `Said::Screens` báo màn hình và chế độ có thể dùng, `Asked::Arrange` nói cách xếp. Hub gửi cách xếp trước khi compositor bật màn hình lần đầu, để
hình không nháy hai lần.

**HDR** làm sau giai đoạn này. smithay 0.7.1 có VRR nhưng chưa có gì cho HDR, nên phải tự làm từ màu của khung hình đến thuộc tính DRM.

**Kiểm tra:** virtio-gpu với hai màn hình trong máy ảo, cắm và rút bằng lệnh. Mỗi trường hợp ở trên chạy với Hub, game toàn màn hình, game
decorated và video.

**Xong khi** mọi dòng trong bảng trên đúng, và cắm rút 20 lần liền không mất game.

### Giai đoạn 6: tắt máy và về dòng lệnh

Người dùng đăng nhập ở dòng lệnh và chạy `credenza`. Khi chạy trực tiếp, Credenza có ba việc:

- **Tắt máy** và **khởi động lại**, qua logind. Người dùng ở phiên đang hoạt động có sẵn quyền. Trình phát được đóng trước, như khi thoát Hub.
- **Về dòng lệnh:** đóng Hub và compositor, trả màn hình và bàn phím lại cho TTY. Cũng phải đúng khi compositor bị `kill -9`.

**Không làm trong kế hoạch này:** màn hình đăng nhập và tự đăng nhập, ngủ, tắt màn hình khi không dùng, phím âm lượng và độ sáng, polkit agent, khoá màn hình, chế độ an toàn,
gói RPM và image. Cũng chưa có **Xwayland**: game chỉ biết X11 không hiện ở đâu cả khi không có desktop.

**Xong khi** kịch bản ở đầu tài liệu chạy được trong máy ảo.

## 4. Kiểm tra chung

Mỗi giai đoạn chỉ xong khi:

- `cargo fmt`, `clippy -D warnings` và `cargo test` sạch, và đã thử trên ứng dụng đang chạy **trong máy ảo**.
- Đã thử **cả toàn màn hình và decorated**, với game, video, truyện và nhạc, có overlay.
- Quay màn hình vẫn đủ khung và tiếng, không qua ScreenCast.
- Game không trễ hơn trước, đo trong cùng máy ảo với bản trước đó.
- Chạy lồng trong một desktop vẫn như cũ.

## 5. Rủi ro

| Rủi ro | Cách giảm |
|---|---|
| Máy ảo không cho thấy lỗi của phần cứng thật: driver Intel và AMD, HDMI, Bluetooth, tốc độ | Không báo là chạy được trên máy thật; ghi rõ trong ADR phần nào chưa thử |
| Máy ảo vẽ bằng CPU nên chậm | Chỉ so sánh hai cách chạy với nhau |
| Màn hình đen và không có đường ra | Tự về như cũ sau 15 giây, Ctrl+Alt+F3 ra terminal khác |
| Compositor hỏng thì mất cả Hub và game | Về dòng lệnh, chạy lại được ngay; RetroArch chỉ đi tiếp từ lần lưu gần nhất |
| Hai cách chạy dần khác nhau | Chỉ `Backend` khác nhau; mọi thứ trên nó dùng chung và được thử cả hai |
| Credenza thành một desktop | Những gì ở mục "không làm" cần được duyệt riêng từng cái |

Kế hoạch này thay đổi luật của dự án: điều 1 trong [`AGENT.md`](./AGENT.md) ("launcher, not a platform"), ADR-0012 và ADR-0043. Người duy trì đã chấp nhận.

## 6. Đã quyết định (2026-12-29)

| | |
|---|---|
| Luật của dự án | Được đổi như trên |
| Bộ gõ tiếng Việt | Không cần |
| Bluetooth | Có, trong `hub-netmgr` |
| Màn hình | Chọn màn hình, độ phân giải, tần số quét. Không có nội dung riêng cho màn hình thứ hai |
| Phiên làm việc | Chỉ tắt máy, khởi động lại, và về dòng lệnh |
| Nền tảng | Fedora; đồ hoạ tích hợp hoặc CPU, chưa cần card rời |
| HDR | Sau giai đoạn 5 |
| Chạy thử | Chỉ trong máy ảo QEMU/KVM |
