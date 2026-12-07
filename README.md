# KoaVoxel (Pure Rust + wgpu Photorealistic Voxel Sandbox)

KoaVoxel은 **100% 순수 Rust**(`wgpu` Vulkan + `WGSL` + `winit` + `egui` + `cpal`)로 새롭게 재작성된 크리에이티브 중심 복셀 샌드박스입니다. 모장/마인크래프트의 리소스나 외부 셰이더 코드를 일절 포함하지 않고, 자체 제작한 프로시저럴 64×64 PBR 텍스처와 8패스 실사형 HDR 셰이더 파이프라인으로 따뜻한 지브리/Complementary/BSL 감성의 풍경을 구현했습니다.

## 주요 특징

- **8패스 실사형 HDR 셰이더 파이프라인 (`wgpu` / `WGSL`)**
  - **3-Cascade CSM 그림자 (`shadow.wgsl`)**: 2048×2048 텍셀 스냅 캐스케이드 + 16-tap 회전 보겔 디스크(Vogel-disk) 하드웨어 PCF 소프트 섀도우
  - **PBR 복셀 라이팅 & GI (`voxel.wgsl`)**: 64×64 프로시저럴 알베도/노멀(Sobel)/ORM(거칠기·금속성·AO·발광) 텍스처 배열(7단 밉맵 + 16× 이방성 필터링), 나뭇잎/들꽃 뒷면 서브서피스 스캐터링, 바람 흔들림, 비 젖음·물웅덩이 반사
  - **분석적 대기 산란 하늘 (`sky.wgsl`)**: 월드 좌표 기반 Rayleigh + Mie 산란, 노을/여명, 태양·달·반짝이는 별·은하수·무지개
  - **3D 볼류메트릭 구름 (`clouds.wgsl`)**: 64³ 3D Perlin-Worley 노이즈 기반 다중 산란/은빛 테두리 구름(지형 깊이 가림 지원) + 복셀 구름 모드 선택 가능
  - **3D 볼류메트릭 빛줄기 (`volumetrics.wgsl`)**: CSM 그림자를 3D 공간에서 레이마칭하는 전방위 God-rays
  - **하프 해상도 GTAO (`gtao.wgsl`)**: 깊이 기반 지오메트리 주변광 차폐 + 양방향 블러
  - **실사형 물 셰이더 (`water.wgsl`)**: Gerstner/FBM 파도, 빗방울 파문, 해저 수중 코스틱스(Caustics), 깊이 기반 굴절, Beer-Lambert 에메랄드-사파이어 흡수, 24스텝 SSR 반사 + 해안가 거품
  - **5-Mip Bloom & AgX 필름 톤매핑 (`bloom.wgsl`, `composite.wgsl`)**: Karis 평균 블룸, AgX 톤매핑, 색감 무드 프리셋(**따뜻한 지브리 감성** / **차분한 포토리얼 자연광** / **몽환 판타지 솔라스**), FXAA
- **Noisium/C2ME 스타일 초고속 청크 로딩 & 흔들림 없는 지평선 안개**
  - 기둥 기후 캐시(`ColumnChunkData`, 11×11 이중선형 보간) + 9×9×9 3D 삼중선형 밀도 보간 + 64-way 스트라이프 생성 락 + 최대 12 워커 스레드 풀 및 프레임당 24청크 GPU 업로드로 넓은 시야(기본 10청크 / 울트라 14청크)에서도 쾌적하게 스트리밍
  - 앞뒤로 출렁이지 않는 고정 반경(`view_radius × 32m`) 지평선 안개와 0.28s 빠른 GPU 4×4 Bayer 페이드인
  - 신규 월드·세션 로드·차원 이동 시 항상 안전한 지면/동굴 개방 공간으로 배치되는 스폰 검증(`ensure_safe_spawn_position`)
  - 조준 블록 와이어프레임 하이라이트(`wireframe.wgsl`) 및 차원·바이옴 맞춤 GPU 월드 파티클(`particles.wgsl`: 꽃잎, 단풍, 반딧불이, 심연 불씨, 천공 별빛)
- **살아 움직이는 복셀 엔티티 전투, 유기적 절차적 마을 & 3개 차원**
  - 7종 관절 애니메이션 엔티티(`MeadowSheep`, `WoodlandDeer`, `ForestFox`, `SkySongbird`, `Villager`, `EmberWisp`, `StarlightWisp`) + AI 배회·유체 회피·**근접 타격(HP 바·넉백·붉은 피격 플래시·쓰러짐 소멸)** + CSM 그림자(`entity.wgsl`, `entity_shadow.wgsl`)
  - 시드와 지형에 맞춰 뻗어 나가는 곡선 도로·다리·바이옴 팔레트·겹치지 않는 구획으로 생성되는 **유기적 절차적 마을(`VillagePlan`)**, 시드/회전 변형 **피라미드·설산 감시탑·성채(`StoneKeep`)·랜드마크·심연 요새·천공 신전** 및 `384×384` 그리드 무한 구조물
  - 직접 걸어 들어가 이동할 수 있는 **심연 화산 차원(`EmberDepths`) · 천공 별빛 차원(`AetherIsles`)** 포탈
- **채팅 & 마인크래프트식 명령어, 살아 숨 쉬는 랜덤 틱 & 유체 물리 (`src/game/commands.rs`, `src/world/random_tick.rs`)**
  - `T` / `/` 키로 여는 채팅창·Tab 자동완성·이력 탐색과 **`/tp`, `/time`, `/weather`, `/gamemode`, `/give`, `/setblock`, `/fill`, `/summon`, `/kill`, `/locate`, `/gamerule`, `/dimension`, `/seed`, `/spawnpoint`** 명령어 지원
  - **랜덤 틱 엔진(`randomTickSpeed`)**: 햇빛/등불 아래 잔디 블록이 인접한 흙(`DIRT`)으로 번져 나가고, 불투명 블록으로 덮인 잔디는 흙으로 되돌아가며, 발광 블록 근처 얼음 융해·갈대/선인장/다시마 성장·이끼 풍화가 실시간 작동
  - 실제 복셀 블록으로 존재하는 **12종 식생(들풀·들꽃·고사리·갈대·연잎·다시마·꽃잎 양탄자)** 및 **지지 블록 파괴 시 연쇄 파괴**(유령 재부활 없음)
  - 물(`WATER`)과 용암(`LAVA`)은 **빈 양동이 / 물 양동이 / 용암 양동이**로 뜨고 붓고, 최단 경사 흐르기·배수·`2×2` 무한 물·흑요석/조약돌/돌 반응을 지원
  - 지하 풀 깊이(`d2 <= 36`) 로딩·눈높이 이하 섹션 우선 스트리밍·동굴 하늘빛 차단으로 동굴 바닥 X-ray 현상 해결
- **지구형 14종 바이옴 3D 지형, 화려한 HDR 라이팅 & 3D 아이콘 (`src/render/`)**
  - 강화된 태양 복사·노을/오로라 하늘(`sky.wgsl`), 금빛 구름 가장자리·고드레이(`clouds.wgsl`, `volumetrics.wgsl`), 이글거리는 용암(`water.wgsl`), 선명한 노멀·깊은 AO·나뭇잎 SSS·0.85 임계값 Bloom(`voxel.wgsl`, `bloom.wgsl`)
  - 96종 블록 & 91개 PBR 텍스처 레이어, 실제 64×64 텍스처 기반 3D 아이소메트릭 블록·식생·입체 금속 양동이 아이콘(`icons.rs`), `cpal` 오디오 엔진

## 빌드 및 실행 방법

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test --release
cargo build --release
.\target\release\koa_voxel.exe
```

## 기본 조작 키

- **이동**: `WASD` (더블탭 `W` 또는 `Ctrl`: 달리기 + 동적 FOV), `Space` 점프 / **더블탭 `Space`: 비행 전환**(착지 시 자동 걷기 복귀), `Shift` 웅크리기(가장자리 낙하 방지)·비행 하강
- **전투 & 블록**: 좌클릭 엔티티 공격/블록·식생 부수기(꾹 누르기 연속), 우클릭 설치/양동이 사용(꾹 누르기 연속), 휠 클릭 스포이드, `1`~`9`/휠 핫바 선택
- **채팅 & 명령어**: `T` 채팅창 열기, `/` 명령어 바로 열기 (`Tab` 자동완성, `↑`/`↓` 이전 명령어)
- **시간/날씨**: `P` 시간 정지, `[`/`]` 시간 조절, `G` 시간대 전환, `Y` 날씨 전환
- **메뉴/기능**: `Esc` 일시정지/뒤로, `F1` HUD 숨김/표시, `F10` 셰이더 & 환경 설정, `E` 인벤토리, `J` 탐험 일지, `F6` 포토 모드, `F2` 스크린샷, `F3` 성능 오버레이, `F11` 전체화면
