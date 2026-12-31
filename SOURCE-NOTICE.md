# Source provenance / 出典と権利

The project licenses its original author-controlled work under Apache-2.0. `src/mp3/huffman.rs` identifies its codewords as normative ISO/IEC 11172-3 Annex B, Table B.7; `src/mp3/tables.rs` also contains standard header, scalefactor and alias-reduction constants. The exact acquisition or derivation path, source edition and redistribution entitlement for those numerical tables have not yet been independently established. Interoperability and prefix/Kraft checks verify behavior, not provenance.

No evidence of copied LAME or FFmpeg implementation code was identified in this limited review; those projects were used as external test references, not bundled runtime dependencies. Their licenses and applicable third-party rights remain unaffected. The regenerated WLS prototype now includes a generator and developer-reported provenance (see PROVENANCE.md). Independent numerical reproduction is within 1e-11, not bit identity, and pertains to the new array only. Earlier unarchived coefficient derivation remains historical/report-based. This is not legal clean-room or redistribution certification. This notice records open provenance questions, not an additional Apache license restriction or legal certification.

自作部分には権利を有する範囲でApache-2.0を適用します。`huffman.rs`はISO/IEC 11172-3附属書B表B.7の規定コード語を出典表示し、`tables.rs`は標準ヘッダ、スケールファクタ、エイリアス低減定数等を含みます。これら数値表の取得・導出経路、参照版、再配布権限は独立確認未了です。相互復号・Kraft等は動作検証であり出典証明ではありません。

限定監査でLAME/FFmpeg実装コードの転載を示す具体的な証拠は確認されず、両者は外部検証用で同梱実行依存ではありません。第三者の権利・ライセンスは不変です。新WLS窓の生成器は今回同梱し、数値再現を1e-11の許容差以内で確認しました。旧係数の未保存導出経緯は報告ベースであり、学習データの完全出典や法的再配布許諾・clean-roomの独立認証ではありません。本記録は未確認事項の明示であり、Apacheに追加制限を設けるものでも法的保証でもありません。

References / 参照:
- [ISO/IEC 11172-3](https://www.iso.org/standard/22412.html)
- [ISO copyright](https://www.iso.org/copyright.html)
- [LAME project](https://lame.sourceforge.io/about.php)
- [FFmpeg legal information](https://www.ffmpeg.org/legal.html)
- [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0.html)

See [developer provenance and tolerance clarification](PROVENANCE.md) and [independent numerical validation](docs/WLS-REGENERATION-VALIDATION.md). / 開発側出典申告と独立検証は[PROVENANCE.md](PROVENANCE.md)及び[WLS再生成検証](docs/WLS-REGENERATION-VALIDATION.md)。
