# Merged-mainline column stream investigation

CL31 head passed its 38 applicable PR checks, but the exact merged commit
68331f395de2604118c6e0215eacc66b557d9f3a subsequently failed debug-tests-ubuntu.
The original 4,096-chunk Gloas TCP regression receives 2,706 chunks and then
reports IoError("bytes remaining on stream"). The full job executed 1,579 tests:
1,578 passed, one failed; nine pre-existing skips remain recorded. A full failed-job
rerun is running on the unchanged merge while the truncation is investigated.
No retry is treated as a source fix and no protocol deadline or expected payload
is changed. The live private PQ network and complete signing histories remain
retained; EL189 and its final-head 16 passing checks remain intact.
