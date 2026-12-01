# Build bằng Docker trên máy local

Build bản **Linux (AppImage + deb)** và **Android (APK)** chỉ cần cài Docker, không cần cài
Rust, Node, JDK hay Android SDK lên máy.

## Docker này làm gì?

- Chỉ chạy **lúc build**: `build.sh` gọi `docker run --rm`, build xong container tự xoá.
- **Không mở port nào**, không có server, không chạy nền.
- Source được mount vào container, file kết quả ghi ra thư mục `build-output/` trên máy.
- Cache (cargo, npm, Gradle, thư mục `target`) nằm trong 2 Docker volume
  `bennovel-cache` và `bennovel-node-modules`, nên lần build sau nhanh hơn nhiều.

## Cách dùng

```bash
./docker/build.sh            # build cả Linux + Android
./docker/build.sh linux      # chỉ AppImage + deb
./docker/build.sh android    # chỉ APK
```

Lần đầu tải image và toolchain khá lâu (khoảng 5–10 GB). Kết quả:

```
build-output/
  BenNovel_<version>_amd64.AppImage
  BenNovel_<version>_amd64.deb
  BenNovel_<version>_android.apk
```

Đổi thư mục kết quả: `OUT_DIR=~/Desktop/bennovel ./docker/build.sh`.

Máy ít RAM (dưới 8 GB) thì giới hạn số job: `CARGO_BUILD_JOBS=2 ./docker/build.sh`.
Muốn giới hạn RAM của container: `DOCKER_MEMORY=6g ./docker/build.sh`.

## Ký APK

**Không truyền keystore**: APK được ký bằng một test key tạo tự động và giữ lại trong volume
`bennovel-cache`. Các bản build local sau dùng lại key đó nên cài đè lên nhau được. Nhưng key này
khác key của bản release trên GitHub, muốn chuyển qua lại thì phải gỡ app trước.

**Dùng keystore thật** (giữ file keystore ngoài repo, không commit):

```bash
export ANDROID_KEYSTORE_PATH=~/keys/bennovel-release.jks
export ANDROID_KEY_ALIAS=bennovel
read -rs ANDROID_KEYSTORE_PASSWORD && export ANDROID_KEYSTORE_PASSWORD   # gõ mật khẩu, không hiện ra
./docker/build.sh android
```

Keystore được mount **chỉ đọc**, mật khẩu truyền vào container bằng tên biến (không nằm trên
dòng lệnh hay trong lịch sử shell). Khi có keystore thật, script build thêm file `.aab` đã ký
để upload lên Google Play.

## Lưu ý

- Image là `linux/amd64`. Trên Mac chip M (Apple Silicon) vẫn chạy được nhưng chậm vì phải giả lập.
- Trên Windows chạy trong WSL2 (hoặc Git Bash) với Docker Desktop.
- Script có tạo/ghi vào `dist/`, `src-tauri/pdfium/`, `src-tauri/gen/android/` trong source
  (đều đã có trong `.gitignore`) và trả quyền sở hữu file về user của bạn khi xong.
- Dọn cache khi cần: `docker volume rm bennovel-cache bennovel-node-modules`.
- Xoá image: `docker image rm bennovel-builder:local`.
- `NDK_VERSION` trong `docker/Dockerfile` phải khớp với `.github/workflows/release.yml`.
