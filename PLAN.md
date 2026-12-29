# Kế hoạch: từ một cửa sổ trong desktop thành phiên làm việc của máy

Đích đến là [issue #2](https://github.com/zen8labs/Credenza/issues/2): bật một máy Linux không có desktop, và thấy Home của Credenza.
Khi đó không còn GNOME lo bàn phím, mạng, màn hình và âm thanh. Kế hoạch này đưa bốn phần đó vào Credenza trước, rồi mới bỏ desktop đi.

Viết ngày 2026-12-29, trên nhánh `own-capture`. Đây là đề xuất, chưa có phần nào được làm. Mỗi giai đoạn có ADR riêng trong
[`DEVELOPMENT.md`](./DEVELOPMENT.md) khi bắt đầu; xong thì xoá phần đó ở đây.

**Xong nghĩa là:** trên một máy không cài desktop, chỉ với tay cầm, người dùng bật máy, vào mạng Wi-Fi, chọn TV và loa, ghép thêm một tay cầm
Bluetooth, chơi một game ở chế độ toàn màn hình và decorated, quay lại màn hình, rồi tắt máy.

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
| 0 | Chốt nền: thử `own-capture` trên máy thật rồi merge | | Có |
| 1 | Bản thử DRM nhỏ, để bỏ đi | 0 | Không |
| 2 | Input: bàn phím, chuột, tay cầm | 0 | Phần lớn |
| 3 | Audio | 0 | Có |
| 4 | `hub-netmgr`: mạng và Bluetooth | 0 | Có |
| 5 | Display và đường ra trực tiếp | 1 | Chỉ phần chọn màn hình |
| 6 | Phiên làm việc: đăng nhập, tắt máy, khôi phục | 2 đến 5 | Không |

Bản thử DRM đứng sớm vì đó là chỗ rủi ro nhất và quyết định cách mô tả màn hình ở giai đoạn 5. Giai đoạn 2, 3 và 4 không phụ thuộc nhau,
và có ích cho người dùng desktop kể cả khi bước cuối bị hoãn.

## 3. Các giai đoạn

### Giai đoạn 1: bản thử DRM

Một nhánh riêng, không merge. Mục đích là trả lời câu hỏi, không phải viết code để giữ.

- `hub-compositor --direct` mở màn hình bằng `DrmOutputManager` của smithay, quyền thiết bị qua libseat, bàn phím và chuột qua libinput.
- Hub và một game RetroArch, toàn màn hình và decorated, trong máy ảo (`qemu`, virtio-gpu), rồi trên máy thật ở một TTY.

Cần biết sau bước này:

- **Compositor có giữ được phiên không khi chạy trong một unit của systemd?** `hub-supervisor` chạy chương trình trong unit của người dùng, nằm
  ngoài phiên đăng nhập. Nếu libseat từ chối, compositor phải là tiến trình con bình thường khi chạy trực tiếp.
- **NVIDIA có chạy không, và hai card thì sao?** Máy phát triển có cả Intel và NVIDIA; màn hình trong máy nối vào Intel, còn mỗi card đều có
  cổng HDMI/DP riêng. Vẽ ở card này và hiện ở card kia cần `renderer_multi`.
- **Độ trễ và khung bị rớt** so với chạy lồng, đo bằng cùng một game.

**Dừng lại nếu** NVIDIA không chạy ổn: khi đó chỉ nhắm Intel và AMD trước, và ghi rõ trong ADR.

### Giai đoạn 2: input

**Hiện có:** `hub-input` đọc tay cầm qua SDL3, gán lại nút, phím theo từng máy console (ADR-0033, ADR-0051). Bàn phím trong compositor luôn theo
mặc định của XKB, không có bộ gõ. Tốc độ chuột do desktop quyết định.

**Người dùng thấy:** mục *Gamepads* trong Settings thành *Input*, có ba trang:

| Trang | Thiết lập | Khi nào có |
|---|---|---|
| Keyboard | Bố cục (một hoặc nhiều), tốc độ lặp phím, độ trễ lặp, bộ gõ tiếng Việt | Luôn; bộ gõ xem bên dưới |
| Mouse | Tốc độ, gia tốc, đảo chiều cuộn, tốc độ cuộn, thuận tay trái | Chỉ khi chạy trực tiếp |
| Gamepads | Đang có, cộng: vùng chết của cần, rung, thứ tự người chơi, mức pin | Luôn |

**Cách làm**

- `hub-core`: các kiểu dữ liệu và trang (`settings/keyboard.rs`, `settings/mouse.rs`, mở rộng `settings/gamepads.rs`). `hub-store` lưu lại.
- `hub-pipe`: `Asked::Keyboard` và `Asked::Mouse`. Compositor dùng `set_xkb_config` và `change_repeat_info`, đều có sẵn trong smithay, nên đổi
  bố cục không cần khởi động lại.
- `hub-input` đọc pin và rung qua SDL, áp vùng chết cho Hub. Trình phát được báo qua cấu hình lúc khởi động: RetroArch và các emulator
  mà Hub cài. **Game PC tự đọc tay cầm nên không theo thiết lập này.**
- Danh sách bố cục đọc từ `evdev.xml` của `xkeyboard-config`.
- **Tiếng Việt:** compositor hỗ trợ `text-input-v3` và `input-method-v2` (smithay có cả hai), với `fcitx5` và `fcitx5-unikey`, đều có trong Fedora.
  Làm cho chế độ trực tiếp trước. Khi chạy lồng phải thử xem có đụng bộ gõ của desktop không.

**Kiểm tra:** gõ bằng từng bố cục vào ô tìm kiếm, một game và trình duyệt trong overlay; gõ tiếng Việt vào ô tìm kiếm và trình duyệt; hai tay cầm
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

**Kiểm tra:** thiết bị ảo trong một PipeWire riêng cho phần tự động; loa, HDMI và tai nghe thật bằng tay. Video quay màn hình vẫn phải có tiếng đúng
thiết bị sau khi đổi.

**Xong khi** cắm TV, chọn TV, và game đang chơi phát tiếng ra TV mà không phải mở lại.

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

**Kiểm tra:** D-Bus giả cho test tự động; Wi-Fi ảo (`mac80211_hwsim`) **trong máy ảo, không bao giờ trên mạng của máy phát triển**; Bluetooth bằng tay với
tay cầm và tai nghe thật.

**Xong khi** máy chưa có mạng vào được Wi-Fi có mật khẩu chỉ bằng tay cầm, và ghép được một tay cầm Bluetooth.

### Giai đoạn 5: display

Chỉ compositor chạm được vào màn hình, nên phần thực thi nằm ở `hub-compositor`. `hub-display` hiện là cửa sổ Slint và theme, không phải chỗ cho
phần này. Cách chọn và xếp màn hình là hàm thuần trong `hub-core`, để test mọi trường hợp mà không cần màn hình.

**5a. Tách đường ra.** Hiện có khoảng 25 chỗ trong sáu file của compositor gọi thẳng cửa sổ winit. Gom chúng sau một `Backend` có hai loại, `Window` và
`Direct`. Bước này không đổi hành vi, merge riêng, và đo lại độ trễ cùng khung bị rớt như ở ADR-0091.

**5b. Một màn hình.** Chạy trực tiếp, chọn độ phân giải, tần số quét, tỉ lệ, xoay, mép hình bị cắt (overscan của TV), VRR.

**5c. Nhiều màn hình.** Mỗi màn hình có một vai trò:

| Vai trò | Hiện gì |
|---|---|
| **Chính** | Hub, trình phát, phần trang trí, overlay. Luôn có đúng một |
| **Lặp lại** | Hình của màn hình chính, co cho vừa |
| **Tắt** | Không gì cả |

- **Mặc định:** cắm TV vào laptop thì TV là chính, màn hình laptop tắt. Người dùng đổi được, và Hub nhớ theo **bộ màn hình đang cắm**, không theo từng cái.
- Màn hình được nhận ra bằng hãng, mẫu và số sê-ri trong EDID; thiếu thì dùng tên cổng.
- Nhịp vẽ theo màn hình chính. Màn hình lặp lại 60 Hz không được làm chậm game 120 Hz.
- Quay màn hình là quay màn hình chính, vẫn lấy từ compositor.
- Đổi chế độ thì hỏi giữ lại không, và **tự về như cũ sau 15 giây**, vì người dùng có thể không còn thấy gì.

Những trường hợp phải đúng:

| Chuyện xảy ra | Kết quả mong muốn |
|---|---|
| Rút màn hình chính khi đang chơi | Game sang màn hình còn lại, được giữ yên và overlay mở ra |
| Tắt TV, và TV báo như bị rút | Không còn màn hình nào thì mọi thứ vẫn sống, hiện lại khi bật TV |
| Bật máy khi TV đang tắt | Vẫn khởi động, có hình khi TV bật |
| Cắm lại bộ màn hình cũ | Về đúng cách xếp đã nhớ |
| Hai màn hình khác tỉ lệ hoặc tần số quét | Màn hình chính không bị ảnh hưởng |
| Không đủ băng thông cho cả hai | Giữ màn hình chính, tắt cái còn lại |
| Màn hình nối vào card đồ hoạ khác | Theo kết quả giai đoạn 1 |

**Khi chạy lồng** chỉ có một thiết lập: Hub toàn màn hình ở màn hình nào.

**Giao tiếp:** `Said::Screens` báo màn hình và chế độ có thể dùng, `Asked::Arrange` nói cách xếp. Hub gửi cách xếp trước khi compositor bật màn hình lần đầu, để
hình không nháy hai lần.

**HDR** để sau. smithay 0.7.1 có VRR nhưng chưa có gì cho HDR, nên phải tự làm từ màu của khung hình đến thuộc tính DRM.

**Kiểm tra:** virtio-gpu với hai màn hình trong máy ảo, cắm và rút bằng lệnh; máy thật với một TV. Mỗi trường hợp ở trên chạy với Hub, game toàn màn hình, game
decorated và video.

**Xong khi** mọi dòng trong bảng trên đúng trong máy ảo, và cắm rút TV thật 20 lần liền không mất game.

### Giai đoạn 6: phiên làm việc

Bốn phần trên chưa đủ để bỏ desktop. Còn lại, **bắt buộc**:

- **Khởi động:** một mục ở màn hình đăng nhập (`wayland-sessions`), và tự đăng nhập bằng `greetd` cho máy chỉ chạy Credenza.
- **Nguồn:** tắt, khởi động lại và ngủ qua logind; nút nguồn; tắt màn hình khi không dùng. Người dùng ở phiên đang hoạt động có sẵn quyền.
- **Khôi phục:** compositor hoặc Hub lỗi thì phiên mở lại. Lỗi ba lần trong một phút thì vào chế độ an toàn: độ phân giải mặc định, không theme.
  Khi chạy trực tiếp, compositor phải tự xử lý Ctrl+Alt+F3 để ra terminal; nếu chính nó treo thì watchdog của systemd kết thúc nó.
- **Phím của máy:** âm lượng, tắt tiếng, độ sáng. Nay desktop nghe chúng.
- **Quyền admin:** không còn ai hỏi mật khẩu (polkit agent). Múi giờ chẳng hạn cần quyền này. Gói cài có một quy tắc polkit chỉ cho đúng những việc đó.
- **Xwayland:** game X11 hiện do desktop hiển thị. Không có desktop thì chúng không hiện ở đâu cả.
- **Clipboard** giữa các lớp, và portal chọn file cho trình duyệt.

**Để sau:** khoá màn hình, nhiều người dùng, thông báo của chương trình khác, máy in, ổ đĩa cắm ngoài.

**Đóng gói:** Flatpak không thể là phiên làm việc. Đề xuất một gói RPM trước, vì cài được lên Fedora có sẵn và gỡ được, rồi một image bootc dựng từ gói
đó. Flatpak vẫn là bản cho người dùng desktop.

**Xong khi** kịch bản ở đầu tài liệu chạy được trên máy thật, và `kill -9` compositor đưa về Home trong vài giây.

## 4. Kiểm tra chung

Mỗi giai đoạn chỉ xong khi:

- `cargo fmt`, `clippy -D warnings` và `cargo test` sạch, và đã thử trên ứng dụng đang chạy.
- Đã thử **cả toàn màn hình và decorated**, với game, video, truyện và nhạc, có overlay.
- Quay màn hình vẫn đủ khung và tiếng, không qua ScreenCast.
- Game không trễ hơn trước: hiện nay một nửa số khung chờ dưới 0,7 ms, không khung nào rớt.
- Chạy lồng trong GNOME vẫn như cũ.

## 5. Rủi ro

| Rủi ro | Cách giảm |
|---|---|
| Driver NVIDIA khi chạy trực tiếp | Biết ở giai đoạn 1, trước khi viết phần lớn code |
| Màn hình đen và không có đường ra | Tự về như cũ sau 15 giây, chế độ an toàn, đường ra terminal, watchdog |
| Compositor hỏng thì mất cả Hub và game | Phiên tự mở lại; RetroArch chỉ đi tiếp từ lần lưu gần nhất |
| Hai cách chạy dần khác nhau | Chỉ `Backend` khác nhau; mọi thứ trên nó dùng chung và được thử cả hai |
| Credenza thành một desktop | Mục "để sau" ở trên cần được duyệt riêng từng cái |

Kế hoạch này thay đổi luật của dự án, nên cần duyệt trước: điều 1 trong [`AGENT.md`](./AGENT.md) ("launcher, not a platform"), ADR-0012 và ADR-0043.

## 6. Cần quyết định

1. **Bluetooth nằm trong `hub-netmgr`?** Đề xuất: có. Cách khác là một crate riêng, sạch tên hơn nhưng lặp lại phần D-Bus.
2. **Màn hình thứ hai có cần nội dung riêng không?** Ví dụ lời bài hát, hướng dẫn chơi, hay màn hình dưới của Nintendo DS. Đề xuất: chưa. Bảng vai trò ở 5c
   để ngỏ chỗ cho vai trò thứ tư.
3. **Phần cứng nào trước?** Đề xuất: Intel và AMD chắc chắn, NVIDIA theo kết quả giai đoạn 1.
4. **Bản Linux nào?** Đề xuất: Fedora, vì gần với Bazzite đang được hỗ trợ.
5. **Video HDR mất từ ADR-0091 có chờ được không?** Đề xuất: chờ đến sau giai đoạn 5.
