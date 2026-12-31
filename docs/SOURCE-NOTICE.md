# Source provenance / 出典と権利

The project licenses its original author-controlled work under Apache-2.0. `src/mp3/huffman.rs` identifies its codewords as normative ISO/IEC 11172-3 Annex B, Table B.7; `src/mp3/tables.rs` also contains standard header, scalefactor and alias-reduction constants. The exact acquisition or derivation path, source edition and redistribution entitlement for those numerical tables have not yet been independently established. Interoperability and prefix/Kraft checks verify behavior, not provenance.

No evidence of copied LAME or FFmpeg implementation code was identified in this limited review; those projects were used as external test references, not bundled runtime dependencies. Their licenses and applicable third-party rights remain unaffected. The prototype-filter generator is also not bundled; historical descriptions differ and its derivation remains to be confirmed. This notice records open provenance questions, not an additional Apache license restriction or legal certification.

自作部分には権利を有する範囲でApache-2.0を適用します。`huffman.rs`はISO/IEC 11172-3附属書B表B.7の規定コード語を出典表示し、`tables.rs`は標準ヘッダ、スケールファクタ、エイリアス低減定数等を含みます。これら数値表の取得・導出経路、参照版、再配布権限は独立確認未了です。相互復号・Kraft等は動作検証であり出典証明ではありません。

限定監査でLAME/FFmpeg実装コードの転載を示す具体的な証拠は確認されず、両者は外部検証用で同梱実行依存ではありません。第三者の権利・ライセンスは不変です。窓係数の生成器も未同梱で、記録の説明に差があり導出は未確認です。本記録は未確認事項の明示であり、Apacheに追加制限を設けるものでも法的保証でもありません。

References / 参照:
- [ISO/IEC 11172-3](https://www.iso.org/standard/22412.html)
- [ISO copyright](https://www.iso.org/copyright.html)
- [LAME project](https://lame.sourceforge.io/about.php)
- [FFmpeg legal information](https://www.ffmpeg.org/legal.html)
- [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0.html)


0.2.5/0.2.6 and 0.2.6 CLI r1 preserve the original normative codeword and codec tables; the unanswered rights/provenance questions remain open. The resampler uses a known windowed-sinc approach; attribution is described in the updated paper. Public distribution has not been performed.

0.2.5/0.2.6、および0.2.6 CLI r1でも元規定符号語・数値表は不変。上記未確認の権利来歴は解消していません。リサンプラーは既知の窓付きsincであり、更新論文に先行出典を記載。公開未実施。
