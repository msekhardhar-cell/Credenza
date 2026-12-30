# Kế hoạch: GPU của NVIDIA, AMD và Intel

> Viết bằng tiếng Việt như các kế hoạch trước. Mã, chú thích, commit và tài liệu khác vẫn bằng tiếng Anh.

**Trạng thái (2026-12-30):** đã duyệt. Giai đoạn 0 và 1 xong, giai đoạn 3 xong phần không phụ thuộc NVIDIA. Đang chờ giai đoạn 2, cần người duy trì. Thay cho giai đoạn 5 của `PLAN_IMAGE.md`.

## 1. Đã chốt

- **Giữ Fedora.** Kernel đã có `sched_ext`, `ntsync`, nhịp 1000 Hz, `xe` và `amdgpu` cho card đời cũ. Shim và kernel đã ký.
- **Card có màn hình làm hết:** Hub, trò chơi, video. Cả hai card đều có màn hình thì theo trang *Display*, chưa chọn thì card rời rồi iGPU. CPU chỉ vẽ khi card có màn hình không có driver (ADR-0105).
- **Không hỗ trợ máy có hai card rời.** iGPU cùng một card rời thì có.
- **RPM Fusion:** có. Gói video của Intel và AMD nằm sẵn trong image (ADR-0108, đổi ngày 2026-12-30). Driver NVIDIA chỉ tải sau khi người dùng đồng ý.
- **NVIDIA:** driver chính hãng, bảng mã card nằm trong mã nguồn, module dựng trên máy người dùng (akmods) để khớp kernel. GTX 16 và RTX trở lên trước; GTX 900 và GTX 10 để sau, bằng nhánh 580xx.
- **AMD:** không có máy thật, chỉ thử bằng QEMU. Tài liệu phải ghi "AMD: chưa thử trên card thật".

## 2. Các giai đoạn

### Giai đoạn 0: phần nền, cho mọi card — xong
- [x] 0.1 Chờ driver thật, không mở card tạm của firmware (`simpledrm`), tối đa đến giây 20 kể từ khi bật máy
- [x] 0.2 Card biến mất thì Credenza kết thúc, không đứng hình (ADR-0104)
- [x] 0.3 Chọn card theo màn hình; trang *Display* có màn hình của mọi card; đổi sang card khác thì khởi động lại, không làm giữa lúc đang chơi
- [x] 0.4 Bản cập nhật làm mất driver đồ hoạ thì máy tự quay về
- [ ] 0.5 Trò chơi và mpv có dùng đúng card đó không, cả với Vulkan: chỉ thử được trên máy hai card thật, cùng giai đoạn 2

*Đã thử trong máy ảo:* driver đến muộn, driver không đến, driver đến sau khi đã thôi chờ, hai card, rút và cắm màn hình lúc rảnh và lúc đang chơi, rút card, và bản cập nhật mất driver.

### Giai đoạn 1: Intel và AMD — xong, AMD chưa thử trên card thật
- [x] 1.1 Gói video, vì gói của Fedora thiếu H.264. Thử lần lượt driver nào chạy, không cần bảng:
  Intel từ Broadwell `intel-media-driver` (8 MB), cũ hơn `libva-intel-driver` (1 MB), AMD `mesa-va-drivers-freeworld` (15 MB, phải cùng bản với Mesa: lệch thì chờ, không gỡ)
- [x] 1.2 Thử mã hoá vài khung hình thật; trang *Hardware* nói có quay được không
- H.265: có mở cho phim hay không là việc riêng (ADR-0101)

### Giai đoạn 2: thử NVIDIA thật, trước khi làm phần cài
- [ ] 2.1 `hub-desktop` từ một console trên máy của người duy trì, do người duy trì chạy hoặc cho phép: hình, đổi console, trò chơi, video, quay
- [ ] 2.2 Quay màn hình bằng iGPU Intel trên máy đó. Riêng bộ mã hoá đã chạy với gói của RPM Fusion

**Cổng quyết định:** 2.1 không lên hình thì dừng phần NVIDIA ở đây.

### Giai đoạn 3: kiểm tra và cài ở lần mở đầu
- [x] 3.1 Bảng *Welcome* thêm một dòng về driver. Có mạng thì tự kiểm tra, rồi **hỏi một lần cho mọi thứ còn thiếu**, nói rõ dung lượng, nguồn và giấy phép
- [x] 3.2 Đồng ý thì bật RPM Fusion, tải và cài, vẫn chơi được. Từ chối thì không hỏi lại; cài sau được ở *Settings › Utilities › Hardware*
- [x] 3.3 Kiểm tra card đồ hoạ, mã hoá video, Wi-Fi, Bluetooth, âm thanh. Thứ không có gói thì chỉ báo
- [x] 3.4 Cài **trong `root-next`**; hỏng thì máy như cũ. Mời khởi động lại, lần sau kiểm tra card có vẽ không
- [ ] 3.5 NVIDIA: tra bảng, dựng module trong bản sao. Bản cập nhật có kernel mới mà thiếu module thì không đổi sang
- [x] 3.6 Kiểm tra lại khi đổi card; không có mạng thì thử lại khi có
- [ ] 3.7 Secure Boot đang bật: nói rõ, chưa cài driver NVIDIA. Nạp khoá để sau
- [ ] 3.8 Flatpak: chỉ kiểm tra và báo. Hiện chỉ báo khi người dùng thử quay mà không được

## 3. Đã kiểm chứng gì

Máy của người duy trì: Intel UHD và NVIDIA Quadro T2000, driver 595.112.13, Fedora 44.

| Thử | Kết quả |
|---|---|
| EGL, GBM, fence trên NVIDIA (không hiện ra màn hình) | Đủ những gì `hub-compositor` cần |
| Đưa hình từ card này sang card kia | Cả hai chiều đều có cách chạy được. Bản trước của kế hoạch này ghi là hỏng, vì phép thử viết sai. Vẫn không dùng, để đơn giản |
| Quay màn hình: `nvh264enc` với đúng tham số của `hub-recorder` | Chạy |
| mpv trong Flatpak đã dựng, video H.264 | `--hwdec=auto` chọn NVDEC, chạy hết video. Đường Vulkan thì không |
| Quay bằng iGPU Intel với gói của Fedora | Không có bộ mã hoá H.264 nào |
| Như trên, với `intel-media-driver` của RPM Fusion (giải nén, không cài) | `vah264enc` chạy: 60 khung hình 1920×1080 |
| Cài `akmod-nvidia` 620.85.02 trong bản sao của image, trong máy ảo | Module dựng được đủ năm cái, nhưng phải gọi `akmods` riêng: gói tự gọi thì bị ngắt khi `dnf5` xong. Tải 577 MB, chiếm 2 GB |
| Gói của AMD lệch bản với Mesa của Fedora | Gặp thật ngày 2026-12-30, vài phút trước khi Fedora theo kịp. Nếu không có `--no-best` thì mọi bản cập nhật của máy bị chặn |

**Chưa thử:** `hub-compositor --direct` trên bất kỳ card thật nào, mọi card AMD, và image hiện tại trên máy NVIDIA. `wiki/Bootable-Image.md` nói máy đó vẫn có hình do CPU vẽ, nhưng image có module `nouveau` mà không có firmware cho nó.

## 4. Rủi ro

| Rủi ro | Cách giảm |
|---|---|
| Fedora ra kernel mà driver NVIDIA chưa theo kịp | 3.5: máy ở lại bản đang chạy |
| Driver hỏng mà Credenza vẫn sống | 0.4, và *Before the last update* trong menu khởi động |
| Dựng module mất vài phút | Vẫn chơi được trong lúc chờ |
| RPM Fusion đổi tên gói hoặc nhánh | Tên gói ở một bảng duy nhất |

## Nguồn

- [RPM Fusion: NVIDIA](https://rpmfusion.org/Howto/NVIDIA), số gói và dung lượng đọc từ kho ngày 2026-12-30
- [Batocera](https://github.com/batocera-linux/batocera.linux/blob/master/package/batocera/gpu/batocera-nvidia/batocera-nvidia), [CachyOS `chwd`](https://github.com/CachyOS/chwd/blob/master/profiles/pci/graphic_drivers/profiles.toml) và [`drm-awaiter`](https://github.com/CachyOS/CachyOS-PKGBUILDS/tree/master/cachyos-drm-awaiter): cách họ tra bảng, cài driver và chờ driver
- [Intel media-driver](https://github.com/intel/media-driver), [Fedora: Hardware Video Acceleration](https://fedoraproject.org/wiki/Hardware_Video_Acceleration)
- [NVIDIA 620.85.02: module mã nguồn mở](https://download.nvidia.com/XFree86/Linux-x86_64/620.85.02/README/kernel_open.html)
