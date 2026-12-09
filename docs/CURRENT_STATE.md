# KoaVoxel Current State

Last updated: 2026-12-09

## Project Goal

KoaVoxel is a 100% pure Rust Windows voxel sandbox (`wgpu` on Vulkan/DX12 + `WGSL` + `winit` + `egui` + `cpal`). The target is a warm-cinematic, photorealistic voxel landscape with Creative building and Survival exploration, wide visibility, smooth streaming, and high-FPS play on RTX 4060 8GB-class hardware.

The repository does not bundle Mojang/Minecraft assets, names, code, shader code, resource-pack contents, or seed-compatible generation.

## Current Executable & Runtime Paths

```text
Executable: target\release\koa_voxel.exe
World root: %LOCALAPPDATA%\KoaVoxel\worlds\<world-id>
Regions:    %LOCALAPPDATA%\KoaVoxel\worlds\<world-id>\regions
Photos:     %LOCALAPPDATA%\KoaVoxel\worlds\<world-id>\photos
Settings:   %LOCALAPPDATA%\KoaVoxel\settings.toml
Controls:   %LOCALAPPDATA%\KoaVoxel\controls.toml
Log:        %LOCALAPPDATA%\KoaVoxel\logs\latest.log
```

## Build & Verification Status

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test --release
cargo build --release
.\target\release\koa_voxel.exe --verify-screenshots verify_shots
```

Verified on 2026-12-09.

- Fix round (2026-12-09): `F5` (and `F4`/`F12`) had no entry in the key-name tables, so the default camera binding never fired; every default binding is now tested to map to a key. Village cottages, L-houses and tower homes generate two-high doors. `/locate` accepts bare names and widens its search. `cargo test --release` passed 65 integration tests.
- Homestead round (2026-12-09): `cargo test --release` passed 63 integration tests and one audio mixer test. New tests cover resonance-circuit propagation (lamps, 15-wire fade, tall doors, barrel ignition, unwired doors), storage-box limits and save round trip, potion effects, experience levels and inscription rules, shaped-block drops, and saving tamed foxes. The release build completed without compiler warnings. `--verify-screenshots` now captures 34 scenes. Scenes 31–34 show a homestead gallery (a lever powering wire, two lit lamps, an open door, a plate circuit, a ladder with see-through gaps, a storage box, a herb cauldron, an inscription table beside 8 bookshelves, and a tamed fox with a scarf), the storage screen, the inscription table, and the survival HUD with the experience bar and potion timers. The log recorded only the driver's present-mode warning.
- Previous round: `cargo test --release` passed 54 integration tests and one audio mixer test. The new tests cover farm irrigation containment, city generation, a 30-day city simulation across four seeds, the city save round trip with seeds above `i64::MAX`, and player trade, investment and mayor actions. The release build completed without compiler warnings.
- The latest `--verify-screenshots` run captured thirty 1600×900 scenes and exited with code 0. Scenes 25–30 show a generated city skyline (office towers, factories with chimneys, apartments, a power plant, a barracks and the domed city hall on asphalt streets with lamps) and the city hall tabs: overview with sparklines and news, companies, politics with the player as mayor, the 5×5 planning map with construction borders, and the goods market.
- The run before that captured twenty-four scenes and exited with code 0. Scenes 22–24 show the village market tab (live prices, stock bars, buy/sell lots, patronage) after a three-day simulation, the citizen tab (names, jobs, activities, coins, mood and satiety), and the inside of a buried vault with two treasure chests, crates and blast barrels while holding the glider. The log recorded only the driver's present-mode warning.
- The previous run captured twenty-one scenes. Scenes 17–21 show the third-person back and front views (armored avatar and the explorer compass marker), the journal challenge grid with an unlocked challenge card, the redesigned pause menu, and photo mode looking back at the avatar at golden hour. The log recorded only the driver's present-mode warning. The explorer compass structure search measured about 0.3 ms per structure type and refreshes every 3 seconds.
- An earlier run captured sixteen 1600×900 scenes, including world mode selection, the Survival inventory and crafting list, the held sword and a world drop, the empty Creative hand, a Survival night camp with the workbench, kiln, bedroll and a dusk wraith, and the station crafting list. The 2026-12-09 run exited with code 0 and logged no errors or `wgpu` validation messages. Earlier runs on 2026-12-08 also verified Survival save/reload and window responsiveness. The Vulkan run on an RTX 4060 exited cleanly. The log recorded the driver's present-mode warning and zero `wgpu` validation errors.
- A fresh Survival launch and reload passed 12 window responsiveness checks and closed with exit code 0. The save retained Survival mode, the reload restored walking, and the inventory cleared an unowned hotbar slot. The stereo device initialized normally.

## Major Implemented Systems

### 플레이 가이드

- **월드 모드**는 생성 화면에서 골라. 크리에이티브에서는 `Space`를 두 번 눌러 비행하고 `E`에서 전체 아이템을 골라 무제한으로 설치할 수 있어. 기존 월드는 크리에이티브로 열려. 서바이벌에서는 빈손으로 시작하고 비행이 잠겨. 좌클릭을 길게 눌러 자원을 캐고, 떨어진 아이템에 다가가면 주워. `Q`로 손에 든 아이템을 하나 버릴 수 있어.
- **제작**은 서바이벌의 `E` → 제작에서 해. 통나무로 판자를, 판자 4개로 **작업대**를 손으로 만들 수 있어. 도구·화덕·잠자리·등불은 작업대 근처(4칸)에서, 제련과 요리는 **화덕** 근처에서만 만들 수 있어. 작업대나 화덕을 우클릭해도 제작 창이 열려. 핫바 슬롯을 고른 뒤 아이템 목록에서 아이템을 누르면 손에 들어.
- **광물과 도구 단계**: 나무 곡괭이는 돌과 석탄, 돌 곡괭이는 철·구리 광석, 철 곡괭이는 금·금강석 광석, 금강석 곡괭이는 흑요석까지 캐. 약한 곡괭이로도 부술 수는 있지만 아주 느리고 아무것도 떨어지지 않아. 석탄·금강석 광석은 바로 보석을 주고, 철·구리·금 광석은 화덕에서 석탄과 함께 주괴로 제련해. 석탄이 없으면 통나무 2개를 화덕에서 구워 석탄을 만들 수 있어. 구리 주괴 3개로 양동이를, 석탄+판자로 호박 등불 2개를 만들어.
- **허기**: 서바이벌에는 체력·허기·기력 막대가 있어. 움직이고 달리고 싸우고 캘수록 허기가 줄고, 허기가 15 이상이면 체력이 천천히 차올라. 허기가 6 이하이면 달릴 수 없고, 0이면 체력이 1까지 줄어들어. 곡물빵·구운 고기·생고기를 들고 우클릭해 먹어. 양·사슴·여우를 잡으면 생고기를 얻어.
- **밤과 어스름 망령**: 지상 세계의 밤에는 마을 밖에서 어스름 망령이 나타나 플레이어를 쫓아와. 검으로 막거나 싸우면 어스름 조각을 떨어뜨리고, 아침 햇빛 아래에서는 타 사라져. 크리에이티브에서는 쫓아오지 않아.
- **잠자리와 귀환**: 양털 3개와 판자 3개로 잠자리를 만들어 놓고 우클릭하면 그곳이 다시 일어날 곳이 돼. 밤에 근처에 망령이 없으면 잠들어 바로 아침이 와. 잠자리가 부서지면 `/spawnpoint` 지점이나 차원 시작점에서 일어나. 금 주괴 2개와 어스름 조각 2개로 만든 **귀환 부적**을 우클릭하면 잠자리로 바로 돌아가.
- **농사**는 `E`에서 괭이를 골라 지상 세계의 흙에 우클릭하면 시작할 수 있어. 씨앗을 들고 밭에 심어. 익은 햇곡을 우클릭하면 다시 자라는 밭과 햇곡 3개, 씨앗 1개를 얻어. 가까운 물이나 비가 성장을 빠르게 해. 들풀을 베어서도 씨앗을 얻을 수 있어.
- **목축**은 햇곡을 들고 양에게 우클릭으로 먹이면 돼. 가까운 두 마리가 먹이를 먹으면 새끼가 태어나고, 자란 양의 양털은 `F`로 거둘 수 있어. 먹이를 준 양과 성장 상태는 월드 저장에 함께 기록돼.
- **거래**는 주민을 바라보고 `F`나 우클릭으로 열어. 햇곡·양털·금 주괴를 주화로 바꾸고, 주화로 씨앗·곡물빵·구운 고기·철 주괴를 살 수 있어. 마을 의뢰는 햇곡과 양털을 함께 받고 일출마다 갱신돼.
- **전투**는 좌클릭으로 공격하고 검을 든 채 우클릭을 길게 눌러 전방을 방어해. 돌검 < 철검 < 금강석 검 순으로 강해. 서바이벌에서는 달리기, 점프, 공격과 방어에 기력이 들고, 곡물빵을 들고 우클릭하면 체력과 기력이 회복돼. 패배하거나 공허에 떨어지면 현재 차원의 시작점에서 다시 일어나.
- **시점**: `F5`로 1인칭 → 3인칭(뒤) → 3인칭(앞)을 돌아가며 바꿔. 3인칭에서는 내 캐릭터가 보이고, 들고 있는 아이템과 입은 갑옷 색이 함께 보여. 카메라가 벽에 닿으면 앞으로 당겨지고, 너무 가까워지면 캐릭터를 숨겨. 앞모습 시점에서는 조준점을 숨겨.
- **포토 모드**(`F6` 또는 일시정지 메뉴): 커서가 풀려 있어서 슬라이더를 바로 쓸 수 있고, 우클릭을 누른 채 둘러봐. `WASD`/`Space`/`Shift`로 이동하고 `Ctrl`로 빠르게 움직여. `F1`로 UI를 숨기고, `F2`나 촬영 버튼으로 찍으면 UI 없는 사진이 저장돼. 날씨 미리보기는 나갈 때 원래 날씨로 돌아가고, 구름과 물은 계속 움직여.
- **보물 상자**: 돌 성채, 사막 피라미드, 고산 감시탑, 화염 성채, 하늘 정자 안에 보물 상자가 있어. 우클릭하면 차원마다 다른 보물(재료 3종 + 희귀품 1개)이 튀어나오고 빈 나무 상자로 바뀌어.
- **도전과제**: 32개의 도전과제가 있어(첫 통나무, 철기 시대, 어둠 사냥꾼, 보물 사냥꾼, 명사수, 하늘섬 방문 등). 달성하면 오른쪽 위에 카드가 뜨고, `J` 일지의 🏆 탭과 일시정지 메뉴에서 진행도와 다음 목표를 볼 수 있어.
- **새 도구**: **활**은 우클릭을 길게 눌러 당겼다 놓으면 화살을 쏘고, 박힌 화살은 다시 주울 수 있어. **망원경**은 우클릭을 누르는 동안 확대해. **탐험 나침반**을 들면 위쪽 나침반에 가까운 유적이 📍로 표시되고 거리가 나와. **건축 지팡이**는 블록 면을 우클릭하면 같은 블록을 최대 3×3으로 한 겹 더 쌓아. **낚싯대**는 물을 우클릭해 던지고, 찌가 가라앉으면 다시 우클릭해 생선(가끔 보물)을 낚아.
- **갑옷**: 철 갑옷(피해 -40%)과 금강석 갑옷(-60%)을 들고 우클릭하면 입어. 인벤토리의 🛡 장비 줄에서 벗을 수 있고, 쓰러지면 갑옷도 떨어뜨려.
- **음식 추가**: 나뭇잎을 부수면 가끔 사과가 떨어져. 사과+금 주괴 2개로 황금 사과(체력 크게 회복)를 만들고, 생선은 화덕에서 구워 먹어. 화덕에서는 점토로 벽돌도 구울 수 있어.
- **살아 있는 마을 경제**: 지상 마을마다 주민 8명(농부·제빵사·목동·광부·대장장이·사냥꾼·백수)이 사는 작은 경제가 돌아가. 주민은 배고픔·피로·주화·행복도를 갖고, 07~16시에는 일터에서 일하고 17~20시에는 광장에서 장을 보거나 쉬고 밤에는 집에서 자. 일한 만큼 햇곡·곡물빵·양털·석탄·철·고기가 시장 재고에 쌓이고, 값은 재고에 따라 매시간 오르내려. 아침마다 벌이가 나은 직업이 있으면 주민이 직업을 바꾸고(예: 빵이 비싸지면 백수가 제빵사로), 채팅에 소식이 떠. 마을 상태는 월드 저장에 함께 기록되고, 멀리 있다 돌아와도 최대 48시간까지 따라잡아.
- **마을 거래소**: 주민을 우클릭하면 📈 시장 탭에서 시세·재고·추세를 보고 주화로 묶음 단위로 사고팔 수 있어(되파는 값은 사는 값의 85%). 모자란 물건을 팔면 평판이 오르고 평판이 높으면 최대 10% 할인돼. 💛 후원(주화 5)은 금고와 주민 행복도를 채워. 👥 주민 탭에는 이름·직업·지금 하는 일·주화·기분·배부름이 나와. 주민 위를 조준하면 이름과 직업, 하는 일이 보여. 기존 교환·의뢰는 📜 탭에 있어.
- **마을 습격**: 서바이벌에서 부유한 마을(금고+재고 가치 40 이상) 근처에 저녁(21~01시)에 있으면 밤마다 한 번 확률로 어스름 망령 2~4마리가 마을로 몰려와. 모두 물리치면 주화 4개와 평판, 주민 행복도를 얻고 '마을 수호자' 도전과제가 열려.
- **탄성 발판·폭약 통·글라이더**: 작업대에서 양털·판자·구리로 **탄성 발판**(밟으면 약 8칸 튀어 오르고 낙하 피해 없음)을, 석탄·어스름 조각·판자로 **폭약 통**을 만들어. 폭약 통을 우클릭하면 3초 뒤 반경 약 3칸을 날리고, 근처 생물과 플레이어에게 피해를 주며 다른 통으로 연쇄 폭발해(보물 상자·차원문·기반암은 안전). 양털 4·판자 3·구리 1로 만든 **글라이더**를 가방에 넣고 떨어지는 중에 `Space`를 누르고 있으면 천천히 앞으로 활공해.
- **지하 보관소**: 지상 구조물 칸의 2/3에 이끼 벽돌로 된 비밀 방이 땅속 약 22칸 아래 숨어 있어. 입구가 없으니 파고 들어가야 하고, 탐험 나침반이 위치를 알려 줘(`/locate vault`). 보물 상자 2개와 나무 상자, 폭약 통이 있어. 도전과제는 이제 25개야(마을 수호자, 큰손 상인, 하늘을 나는 꿈, 쾅!, 지하 탐험가 추가).
- **도시**: 마을과 별개로, 평평한 지상 땅(사막·황무지·설산·화산 해안 제외)의 구조물 칸 4개 중 1개 정도에 104×104 크기 도시가 생겨. 4칸 폭 아스팔트 도로와 가로등이 5×5 구획을 나누고, 구획마다 아파트·상점가·오피스 빌딩·공장·발전소(태양광 패널·냉각탑)·첨단 연구소(서버 랙)·방위군 기지·공원이 있어. 가운데는 돔과 깃발이 있는 시청이야. 탐험 나침반과 `/locate city`로 찾을 수 있고, 들어서면 환영 알림이 떠.
- **도시 경제 시뮬**: 시민(1명이 25명 몫) 최대 72명이 집과 직장을 갖고 출근·장보기·휴식·수면을 해. 발전소가 전력을, 공장이 강재·콘크리트를(제조업), 연구소가 반도체와 로봇을(4차 산업), 상점·오피스가 식료품과 서비스를(서비스업) 만들어. 기업마다 자본·임금·이익이 있고, 적자가 쌓이면 문을 닫아. 시세는 재고에 따라 매시간 바뀌고 남는 물건은 수출돼. 이익이 큰 회사는 건물을 재건축해 키우고, 빈 땅에는 수요에 맞는 건물이 들어서. 빈집이 많은 아파트는 낮게 다시 지어. 일자리와 집이 넉넉하면 인구가 늘어. 공장은 연구가 쌓이면 로봇으로 자동화돼.
- **건설·철거·재건축**: 공사 중인 구획에 플레이어가 가까이 있으면 실제 블록이 바뀌어. 위에서부터 한 층씩 철거하고, 비계를 세운 채 한 층씩 올라가. 플레이어가 서 있는 층 근처는 건드리지 않아. 공사에는 강재와 콘크리트가 들고, 모자라면 공사가 멈춰.
- **정치·국방**: 4개 정당(성장연합·시민복지당·안전수호당·미래과학당)이 세율과 예산(국방·복지·인프라·연구) 공약으로 매주 선거를 치러. 시장 지지율은 행복도와 실업률을 따라가. 방위군은 병력과 장비로 방어력을 내고, 도시가 부유해질수록 위협이 커져. 위협이 높으면 저녁에 망령 무리가 쳐들어와. 서바이벌에서 근처에 있으면 망령이 실제로 나타나고, 모두 물리치면 주화 6개와 평판을 얻어. 자리를 비우면 방위군이 21시에 결판을 내.
- **시청 화면**: 도시 시민을 우클릭하면 열려. 📊 개요(인구·총생산·실업률·행복도·금고·방어력, 14일 추이, 도시 소식), 🏭 기업(투자 주화 5 → 지분 배당금), 🏪 시장(6개 상품 사고팔기), 📮 정치(정당 후원, 평판 30 이상이면 시장 출마), 🗺 도시계획(5×5 지도, 빈 땅에 건물 의뢰)이 있어. 시장으로 당선되면 세율·예산을 정하고, 시 예산으로 철거·재건축·신축을 명령할 수 있어. 도시 시민은 정장(사무직), 주황 작업복(공장·발전소), 국방색(방위군)으로 차려입어.
- **도시 블록과 아이템**: 콘크리트·아스팔트·도로 표시·철골·커튼월 유리·불 켜진 창·네온 간판·태양광 패널·서버 랙·기계 블록·비계, 그리고 강판·반도체·배터리·로봇 코어. 화덕에서 강판(철+석탄)·콘크리트·아스팔트를 굽고, 작업대에서 나머지를 만들어. 도전과제가 28개로 늘었어(도시의 불빛, 시장님!, 주주총회).
- **마을 밭 정비**: 마을 밭이 점토 바닥 위에 흙을 깔고, 테두리를 한 칸 높게 둘러. 가운데 수로의 물이 밖으로 넘치지 않고, 귀퉁이에는 등불이 있어.
- **보관함**: 작업대에서 판자 8개로 만들어. 우클릭하면 보관함(최대 27종류)과 내 가방이 나란히 보이고, 왼쪽 클릭은 묶음 전체, 오른쪽 클릭은 하나만 옮겨. 보관함을 부수면 안의 물건이 쏟아져.
- **문과 사다리**: 문(판자 6개 → 2개)은 위가 비어 있으면 두 칸 높이로 세워지고 우클릭으로 여닫아. 사다리(판자 3개 → 4개)에 붙어서 앞으로 걷거나 점프하면 올라가고, 웅크리면 매달려 있어. 사다리 위에서는 낙하 피해가 없어. 새로 생성되는 마을의 오두막·L자 집·탑 집에도 두 칸 문이 달려 있고, 주민은 닫힌 문을 그냥 지나다닐 수 있어(동물과 망령은 못 지나가).
- **공명 회로**: 레버(우클릭으로 켜고 끔)나 누름판(플레이어·동물이 밟는 동안 켜짐)이 신호를 보내고, 공명선(구리 주괴+어스름 조각 → 12개)이 15칸까지 전해. 공명 램프는 켜지면 밝게 빛나고, 회로에 이어진 문은 신호가 오면 열리고 끊기면 닫혀. 신호를 받은 폭약 통은 1.5초 뒤 터져.
- **물약**: 철 주괴 5개+석탄으로 **약초 가마솥**을 만들고 근처에서 `E` → 제작의 [약초 가마솥] 레시피로 빈 약병(유리 3개 → 4개)에 물약을 달여. 신속·도약·재생·불꽃 저항·아가미·힘·깃털·강철 피부 8종이 있어. 마시면 오른쪽 위에 남은 시간이 보이고, 빈 약병이 돌아와.
- **숨**: 머리가 물에 잠기면 10초 동안 숨을 참을 수 있고(체력 칸 옆 💧 표시), 다 떨어지면 1초마다 체력 2를 잃어. 아가미 물약을 마시면 숨이 줄지 않고 물속에서 빨리 헤엄쳐.
- **경험치와 각인**: 서바이벌에서 몹 처치(적 5, 동물 1), 광석 채굴, 낚시, 보물 상자, 화덕·가마솥 제작으로 경험치를 얻어 핫바 위 초록 막대에 레벨이 쌓여. **각인대**(금강석 2+흑요석 4+양털 2)에서 든 도구에 룬을 새겨: 쾌속(곡괭이·도끼·괭이), 풍요(곡괭이), 예리함(검·도끼), 강궁(활), 수호(갑옷), 물때(낚싯대). 단계마다 레벨과 어스름 조각이 들고, 각인대 주변 2칸에 **서가**(판자 6+갈대 3)를 4개 두면 2단계, 8개 두면 3단계까지 새길 수 있어.
- **여우 동료**: 날고기·생선·구운 고기를 들고 여우를 우클릭하면 길들여져 빨간 목도리를 둘러. 동료 여우는 플레이어를 따라다니다 근처 12칸 안의 적대 몹을 물어 공격하고, 28칸 넘게 멀어지면 곁으로 순간이동해. 최대 8마리까지 지상 세계에 저장돼.
- **차원문**은 완성된 입구를 가까이서 바라보고 `F`를 약 1.35초 동안 눌러 열어. 문이 열린 12초 안에 통과하면 돼. 화산 심연과 하늘섬의 차원문은 지상 세계로 돌아가는 길이야. 기본 상호작용 키는 설정에서 바꿀 수 있어.

### World, Dimensions, Fluids, Random Ticks, Structures, Lighting & Streaming (`src/world/`)

- **Cities** (`src/world/city.rs`, `StructureKind::City = 15`): `city_site` accepts grid cells whose 13 sampled heights span at most 16 blocks above sea level, cached per seed/preset/cell. `stamp_city` writes the street pad at the median height, a 14-deep stone foundation and 70 blocks of clearance. Every building block comes from the pure `building_block(LotState, x, y, z)`, so world generation and the runtime builder always agree. `initial_lots(seed)` lays out the 25 lots (city hall at 12, a level-2 barracks on a corner). `StructureKind::vertical_reach` lets the city stamp reach its full height. `city_placements_near` lists nearby cities for the game loop. Blocks 109–119 are the city blocks (texture layers 106–116).
- Village farm plots sit on a clay basin with a raised trim rim and a gate. The irrigation channel stays inside the rim (`village_farm_irrigation_stays_inside_its_rim`).
- 107 append-only block IDs: `TREASURE_CHEST` (104, gold-banded lid and lock, opens into structure-specific loot and becomes a `CRATE`), `CRATE` (105) and `BRICKS` (106), with texture layers 98–101. Stone keeps, desert pyramids, alpine watchtowers, ember citadels and aether pavilions stamp one treasure chest inside.
- Earlier blocks include garden soil, three Sungrain growth stages at IDs 96–99, and the Survival `WORKBENCH`, `KILN` (light level 13, emissive fire mouth), `BEDROLL`, and `WOOL` blocks at IDs 100–103 with seven new texture layers (91–97). Region storage accepts existing block IDs and writes crop stages as part of the voxel data.
- **Real Breakable Flora & Support Cascades (`src/world/trees.rs`, `mesher.rs`, `world.rs`)**: All surface grass, wildflowers, ferns, reeds, shrubs, mushrooms, lily pads, kelp, and petal carpets are real stored `BlockId`s (`populate_section_flora`) rather than phantom mesher quads. Breaking ground support (`GRASS`, `WATER`, `SAND`/`CACTUS`) triggers `World::cascade_unsupported_around` so flora and stacked cacti break cleanly without reviving upon ground replacement.
- **Living World Random Ticks (`src/world/random_tick.rs`)**: Configurable `randomTickSpeed` drives lit `GRASS`/`SAVANNA_GRASS` spreading onto nearby `DIRT` (`dx,dz in -1..=1, dy in -3..=1`), dark covered-grass decay back to `DIRT`, heat-source `ICE` melting, `REED`/`CACTUS`/`KELP` growth, wet moss cobblestone weathering, and mud-to-clay baking.
- **Authentic Flowing Fluids & Bucket Mechanics (`src/world/fluids.rs`, `mesher.rs`)**: Fluids ignore solid-block break/place (`RaycastMode::SolidOnly`) and are collected/placed with Empty/Water/Lava Buckets. Cellular simulation supports steepest-descent BFS downhill routing, draining, 2×2 infinite water sources, flora washing, and water+lava reactions (`OBSIDIAN`, `COBBLESTONE`, `STONE`).
- The **terrain generator** uses cached bilinear columns and world-aligned trilinear density grids for terrain, biome lookup, and feature elevations. Surface material checks include the voxel layer above section boundaries. Ember and Aether generation reuse horizontal noise across density layers.
- Trees use the same root height and full crown reach in every section. Structure and road footprints reserve clearance for entire trees before stamping. Fallen logs require four consecutive supported ground cells. These generation fixes apply when a section is generated.
- **Village** road centerlines connect to the plaza with one-block elevation steps. Parcels reserve the rotated foundation, roof, and windmill clearance, with paths from entrances to streets. Starter gateways sit outside village bounds. Procedural placement and `/locate` use the same reservations, and Aether pavilions require island ground below the center and corners.
- `World::ensure_safe_spawn_position` loads sections as ground and body clearance are checked. Fresh worlds start in `MovementMode::Walking`.
- Padded `34×34×34` skylight + emissive blocklight BFS solver (`compute_chunk_light_with_gen` sealing deep caves from surface skylight leaks) & neighbor-aware greedy mesher (`build_section_mesh_with_world`) rendering ONLY real stored voxels with 4-corner smooth AO + sky/block lighting and waterlogged `KELP`.
- **Streaming** skips the per-frame wanted-set rebuild (tens of thousands of set inserts and section-map read locks) while the center section, radius, in-flight count and uploaded count are unchanged and no actionable rebuild is pending. It still rescans at least every 150 ms, and the renderer prunes chunks only after a new scan.
- **Streaming** covers the full build height (Y -64 through 319) in nearby columns. Workers generate column metadata, and the frame loop uses cached bounds as they become available. Empty sections skip neighbor generation, lighting, and meshing. CPU eviction retains the neighboring data needed by active meshes, and upload checks the revisions used for lighting and geometry. Fluid, random-tick, command, and neighboring edit rebuilds share the bounded background queue.
- **Region storage** loads existing `KOAV` v1 sections. Autosave and exit flush serialize writes of the latest dirty revision per section and replace the destination atomically. Failed saves keep the active world's dirty sections available for retry. Unsaved sections use the revised generator, so old and new generated features can meet at region boundaries.
- **World metadata** stores the Creative or Survival choice at creation. Saves that predate this field load as Creative. Seeds above the TOML signed integer range are stored as decimal strings, and existing integer seeds load directly.

### Living Voxel Entities, Combat, Chat & Authentic Controls (`src/game/`)
- **Entity Combat & AI (`src/game/entities.rs`)**: 8 articulated voxel species (`MeadowSheep`, `WoodlandDeer`, `ForestFox`, `SkySongbird`, `Villager`, `EmberWisp`, `StarlightWisp`, `DuskWraith`) with `raycast_entity`, `damage_entity` knockback/hurt-flash/panic flee/topple death animation, mini HP bar below crosshair, `/summon`, and `/kill`.
- The spawn cycle populates villages as players approach their loaded terrain.
- Living entities resolve body collisions with nearby entities and the local player. Ember wisps approach and strike players. Damage, stamina, guard direction, recovery food, and same-dimension respawn are part of the single-player simulation.
- **Survival progression (`src/game/items.rs`)**: append-only items 265–278 add coal, iron/copper/gold ingots, diamond, stone/iron/diamond pickaxes, iron/diamond swords, raw/cooked meat, dusk shards and the recall charm. `masonry_requirement` gives each stone/ore a pickaxe tier and hardness used by `mining_seconds` and `block_drops`. Recipes carry a `Station` (`Hand`, `Workbench`, `Kiln`), and `find_nearby_stations` scans a 9×6×9 box around the feet while the inventory is open. Crafting checks the station again before exchanging items.
- **Adventure gear (`src/game/quests.rs`, items 279–290)**: bow and arrows (`Arrow` projectiles with gravity, entity and block hits, stuck arrows that can be picked up), spyglass zoom, explorer compass (`locate_nearest_structure` refreshed every 3 s while held), builder wand (extends up to 3×3 matching blocks by one layer), iron/diamond armor (`Inventory::armor`, `protection()`), apples (leaf `bonus_drop`), golden apples, fishing rod (`FishingLine` bite window), raw/cooked fish. `treasure_loot` is deterministic per world seed, position and dimension.
- **Challenges**: `ChallengeBook` is a 64-bit set saved in `JournalState::challenges` (`#[serde(default)]`), alongside `treasures_opened` and `fish_caught`. Twenty challenges unlock from crafting, mining, combat, sleeping, trading, travel, dimensions, photo mode and gear use.
- **Camera views (`src/game/player.rs`)**: `CameraView` cycles with `F5`. `third_person_camera` places the camera 4.2 blocks from the eye and pulls it in when a solid-block raycast hits. `emit_player_avatar` draws an articulated avatar through the entity pipeline with walk, sneak and swing animation, held item and armor tint. The first-person held view renders only in first person.
- **Photo mode fixes**: entering from the pause menu now initializes the camera; the cursor stays free and the right button looks around; weather previews are restored on exit; sky time keeps advancing; `F1` toggles the photo UI; captures skip the egui overlay; mouse-button releases over the UI are no longer swallowed.
- **Hunger and night (`src/main.rs`)**: effort (walking, sprinting, jumps, attacks, mining) accumulates exhaustion that lowers `Homestead::hunger`. Well-fed players regenerate, starving players lose health down to 1, and sprinting needs hunger above 6. `DuskWraith` spawns in the Overworld when daylight is below 0.22, at least 24 blocks from the player and 44 blocks from villages (at most six), chases Survival players within 26 blocks, and burns under open sky when daylight exceeds 0.40.
- **Bedroll respawn**: right-clicking a bedroll stores it in `Homestead::bed`. At night with no hostile within 10 blocks, it skips to sunrise and advances the dawn counter. Death and the recall charm return to the bedroll, then `/spawnpoint`, then the dimension start.
- `Homestead` stores cultivated plots, managed sheep, health, hunger, the bedroll position, and trade commissions. The unified `Inventory` stores item counts and hotbar assignments. Existing saved pouch contents migrate into it on load. Drops retain their dimension and motion in the session save and expire after five minutes of active gameplay.
- **Chat and commands** support `Tab` completion and command history. Creative enables world-editing, item, flight and time-changing commands. Survival supports inspection commands such as `/pos`, `/seed`, `/locate` and `/time query`. `/gamemode` reports the mode saved in world metadata. `/locate` also accepts a bare name (`/locate city`, `/locate 사막`): it is tried as a structure, then as a biome. Structure search covers about 1.5 km first and widens to about 4 km when nothing is found.
- **Player controls** share crouching with ledge protection, swimming, view bobbing, and sprint FOV. Creative enables double-tap `Space` flight and time presets. Survival adds stamina and the elapsed mining time for the targeted block and selected tool. `F1` hides the HUD.
- Coordinate arguments must be finite and within ±8,000,000 blocks. `/fill` validates the 4,096-block and 64-section limits before applying its block batch and updating affected lighting, fluids, and dependent plants. The HUD, journal, and `/locate biome` report Overworld biomes only in the Overworld.

- **Homestead systems** (`src/game/alchemy.rs`, `src/game/circuits.rs`): blocks 120–134 (storage box, door closed/open, ladder, lever, wire, pressure plate, lamp on/off, herb cauldron, inscription table, bookshelf). Doors, ladders, levers, wire and plates are *shaped* blocks: `mesher::shaped_boxes` emits small boxes into the cutout bucket, and `voxel.wgsl`/`shadow.wgsl` alpha-test ids 121–129. `circuits::solve` walks up to 768 parts and returns state changes and barrels to ignite. `Homestead` stores `storage`, `effects`, `experience`, `inscriptions` and `companions`. Items 296–304 are the glass vial and 8 potions, brewed at `Station::Cauldron`. Challenges 28–31 are Brewer, Engineer, Inscriber and BestFriend.

### Photorealistic `wgpu`/WGSL Render Graph (`src/render/`)
1. **3-Cascade CSM Shadow Maps (`shadow.wgsl`, `entity_shadow.wgsl`)**: Texel-snapped cascades covering both terrain/flora cutouts and living entities.
2. **Scene G-Buffer + HDR Radiance + Entities + Sky (`voxel.wgsl`, `entity.wgsl`, `sky.wgsl`)**: `Rgba16Float` HDR color + `Rgba16Float` world normal/roughness + Reverse-Z `Depth32Float`. Uses `64×64×91` procedural PBR arrays (7 mips, 16× anisotropy), stronger tactical normal relief, deep voxel AO, leaf SSS, golden emissive blocklight flicker, shimmering night aurora ribbon, cave below-horizon darkening (`y < 52`), rock-steady fixed `view_radius * 32.0` horizon fog, and world-space sky dome (`z = 0.0`).
3. **Half-Res GTAO + Bilateral Blur (`gtao.wgsl`)**: Horizon-based AO in `R8Unorm`.
4. **Half-Res 3D Volumetric Clouds (`clouds.wgsl`) & Volumetric God-Rays (`volumetrics.wgsl`)**: Depth-clipped 3D Perlin-Worley clouds at `Y = 215..295` with golden-hour silver lining + boosted 3D CSM-marched volumetric god-ray shafts.
5. **Translucent Water, Flowing Lava, Portals, Particles & Block Wireframe (`water.wgsl`, `particles.wgsl`, `wireframe.wgsl`)**: Depth-guarded water caustics & ripples, animated molten lava veins & cooling basalt crusts, swirling portals, 384 world-anchored GPU particles, and targeted block wireframe highlight.
6. **5-Mip Karis Bloom (`bloom.wgsl`)**: Lowered `0.85` HDR bloom threshold for vivid sun/lava/portal glow.
7. **Final compositing** filters geometry edges before bloom and atmospheric effects, then applies exposure, AgX grading, and submersion tint. The first-person view renders the arm and selected item after compositing and before the HUD. The searchable inventory shares tool, resource, and block icons with the hotbar. The redesigned HUD shows ten-pip health and hunger rows, a stamina bar and armor protection, a mining ring around the crosshair, bow draw and fishing bite indicators, a spyglass lens, the explorer compass target on the compass strip, and slide-in challenge cards. The pause menu has a two-column layout with challenge progress and shortcuts, and the journal has record and challenge tabs.

### Procedural audio

- The stereo mixer adds differentiated grass, gravel, wood, stone, snow, and water foley, plus cues for impact, defense, digging, harvesting, feeding, trade, and gateway resonance.
- Weather, daylight, terrain shelter, depth, and dimension shape the ambience. Overworld wildlife, Ember Depths rumble, and Aether Isles wind share a smoothly changing stereo mix with an original procedural bell motif. Immersion damps the mix and nearby active gateways hum.
- A bounded event queue feeds the fixed voice pool. The output stream supports floating-point and common integer device formats and falls back to silence when the device is unavailable.
