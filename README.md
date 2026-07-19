# KoaVoxel

KoaVoxel은 Windows용 C++20/Vulkan 크리에이티브 복셀 어드벤처야.
자연스러운 지형, 빠른 비행과 안전한 청크 스트리밍, 월드 공간 구름과
햇빛, 건축과 사진 촬영을 원본 코드·절차 에셋으로 구현한다. Mojang 또는
Minecraft의 에셋, 코드, 셰이더, 리소스팩과 시드 호환 데이터는 포함하지
않는다.

현재 구현 범위와 남은 작업은
[`docs/IMPLEMENTED_FEATURES.md`](docs/IMPLEMENTED_FEATURES.md)에 구분해 두었다.

## 빌드와 테스트

Visual Studio 개발 환경을 거쳐 Release를 빌드한다.

```powershell
cmd.exe /d /s /c "call ""C:\Program Files\Microsoft Visual Studio\18\Community\Common7\Tools\VsDevCmd.bat"" -arch=x64 -host_arch=x64 && cmake --build --preset windows-debug --config Release"
```

코어 테스트를 실행한다.

```powershell
cmd.exe /d /s /c "call ""C:\Program Files\Microsoft Visual Studio\18\Community\Common7\Tools\VsDevCmd.bat"" -arch=x64 -host_arch=x64 && cmake --build --preset core-only"
ctest --preset core-only
```

실행 파일:

```text
build\debug\Release\koa_voxel.exe
```

렌더러 공용 ABI나 `OverlayState`를 바꾼 뒤 새 UI 데이터가 비어 보이면
오래된 객체 파일을 배제하기 위해 한 번 클린 빌드한다.

```powershell
cmd.exe /d /s /c "call ""C:\Program Files\Microsoft Visual Studio\18\Community\Common7\Tools\VsDevCmd.bat"" -arch=x64 -host_arch=x64 && cmake --build --preset windows-debug --config Release --clean-first"
```

## 기본 조작

아래 표는 기본값이다. 게임 안 `Settings`의 `Controls` 페이지에서 주요
게임플레이 조작을 바꿀 수 있다.

| 입력 | 동작 |
| --- | --- |
| 마우스 | 시점 회전 |
| `W` `A` `S` `D` | 수평 이동 |
| 앞으로 키(`W`) 두 번 연타 | 두 번째 입력을 누르는 동안 빠르게 이동 |
| `F` | 걷기 / 비행 모드 전환 |
| `Space` | 걷기 중 점프 / 비행 중 상승 |
| 왼쪽 `Shift` | 비행 중 하강 |
| 왼쪽 `Ctrl` | 빠른 이동 |
| 좌클릭 / 우클릭 | 블록 제거 / 설치 |
| 가운데 클릭 | 바라보는 블록을 현재 핫바 칸으로 가져오기 |
| `1`-`9` / 마우스 휠 | 핫바 선택 |
| `E` | 크리에이티브 인벤토리 |
| `J` | 탐험 저널 |
| `F6` | 포토 모드 |
| `F2` / `Shift+F2` | 사진 / 2배 요청(현재 기본 해상도 안전 강등) |
| `P` | 천문 시간 정지 / 재개 |
| `[` / `]` | 시간 1,000틱 이동 |
| `T` | 일출·정오·일몰·자정 순환 |
| `F10` | 설정 |
| `F11` / `Alt+Enter` | 전체화면 전환 |
| `Esc` | 일시정지 메뉴 또는 현재 화면 뒤로 |

HUD에는 현재 `WALKING` 또는 `FLYING` 상태와 빠른 이동 중 `FAST`가
표시된다. 앞으로 연타 판정은 `W` 글자가 아니라 `Move Forward` 액션을
기준으로 하므로 키를 바꾼 뒤에도 작동한다. 새 월드와 이동 모드 필드가 없는
예전 세션은 안전하게 비행으로 시작하며, 이후 선택한 상태는 세션에 저장된다.

## 조작 변경

`F10`으로 Settings를 열고 고정 키 `Tab`을 누르면 `Controls` 페이지로
전환된다. 각 액션은 Primary와 Secondary 두 칸을 가진다.

- 좌우 방향키: 변경할 액션 선택
- 상하 방향키: Primary / Secondary 선택
- `Enter`: 다음 키·마우스 버튼·휠 입력 받기(휠은 누르고 있을 수 없는
  입력이므로 이동·상승·하강·가속에는 지정되지 않음)
- `Backspace`: 선택한 바인딩 지우기
- `R`: 전체 조작 기본값 복원
- 충돌 표시 뒤 `Enter`: 기존 일반 바인딩을 해제하고 새 바인딩 적용
- 입력 대기 중 `Esc`: 변경 취소

변경은 즉시 `%LOCALAPPDATA%\KoaVoxel\controls.ini`에 원자적으로 저장된다.
파일을 읽지 못하거나 지원하지 않는 버전이면 전체 기본값으로 복구하고,
잘못된 개별 항목은 무시해 그 액션의 안전한 기본값을 유지한다.
메뉴 복구에 필요한 `Esc`, 방향키, `Enter`, `Tab`, `F11`은 고정되어 다른
액션에 빼앗기거나 해제되지 않는다. `Alt+Enter`도 전체화면 복구 입력으로
계속 사용할 수 있다.

## Esc 메뉴

플레이 중 `Esc`를 누르면 다음 메뉴가 열린다.

- Resume
- Settings
- Return to Title
- Save and Quit

Return to Title과 Save and Quit은 지역, 세션, 저널, 월드 메타데이터 저장을
끝낸 후 이동하거나 종료한다. 저장 실패 시 게임 월드를 버리지 않고 오류
복구 화면으로 이동한다. 명시적 저장은 창과 렌더링을 멈추지 않는 프레임
단위 작업이며, Saving 화면과 창 제목에서 진행률을 확인할 수 있다.

## 크리에이티브 인벤토리

`E`로 연다. Air와 Bedrock을 제외한 36개 배치 가능 블록, 네 분류,
영문 검색, 페이지, 장식 보상 잠금, 9칸 핫바 배정을 지원한다.

- 방향키: 블록 선택
- `Tab` 또는 탭 클릭: All/Nature/Building/Decorative 전환
- 영문·숫자 입력, `Backspace`, `Ctrl+Backspace`: 검색 편집
- 휠: 페이지 전환
- `1`-`9` 또는 아래 핫바 클릭: 배정 대상 칸 선택
- `Enter` 또는 해금 블록 좌클릭: 핫바 배정
- `Esc`: 인벤토리 닫기

기본 블록은 처음부터 사용할 수 있고, 장식 블록 12개는 저널 도전 보상으로
해금된다. 잠긴 블록은 보이지만 핫바에는 넣을 수 없다.

## 저장과 로그

```text
월드: %LOCALAPPDATA%\KoaVoxel\worlds\<world-id>
설정: %LOCALAPPDATA%\KoaVoxel\settings.ini
조작: %LOCALAPPDATA%\KoaVoxel\controls.ini
로그: %LOCALAPPDATA%\KoaVoxel\logs\latest.log
```

블록은 8초마다, 세션·저널·메타데이터는 15초마다 자동 저장된다. 일시정지,
사진 저장, 타이틀 복귀와 종료 때도 저장한다. 기존 `natural-v2`는 Classic
월드로 등록하고, 예전 `worlds\default`는 숨긴 채 보존한다.

오디오는 외부 게임 에셋 없이 XAudio2로 UI, 블록 재질, 바람, 비, 잔잔한
패드 음향을 절차 합성한다. 기본 출력 장치가 실패하면 활성 출력 장치를
다시 탐색하며, 최종 실패 시 원인을 HRESULT와 함께 로그에 남기고 게임은
무음으로 계속 실행한다.

## 렌더링 원칙

태양, 달, 코로나와 무지개는 화면에 붙인 효과가 아니라 월드 공간
`dot(rayDir, sunDir)` 모델을 사용한다. 구름은 지형 메시와 분리된 비동기
월드 공간 메시이며, reverse-Z 깊이를 이용한 햇살과 비·젖음·무지개를
저비용 래스터 효과로 합성한다. 자세한 규칙은
[`docs/SKY_SUN_RENDERING.md`](docs/SKY_SUN_RENDERING.md)를 참고한다.

## 현재 제한

- 임의 월드 전환과 새 월드 생성 UI는 아직 완전히 연결되지 않았다.
- 대형 브러시·선·평면·상자 코어는 있으나 플레이 입력과 미리보기는 미완성이다.
- DirectWrite 한글 UI, 비콘/목표 UI, 코아 튜토리얼, 사진 썸네일·갤러리는 미완성이다.
- 생존, 전투, 제작, 멀티플레이, 게임패드는 첫 버전 범위에 포함하지 않는다.

더 정확한 상태표와 검증 결과는
[`docs/IMPLEMENTED_FEATURES.md`](docs/IMPLEMENTED_FEATURES.md)에서 확인할 수 있다.
