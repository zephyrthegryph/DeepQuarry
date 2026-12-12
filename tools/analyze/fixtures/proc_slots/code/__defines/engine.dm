// Markers expand to nothing (the analysis engine reads them from text).
#define PROC_SLOT(param)
#define PROC_REF(X) (nameof(.proc/##X))
#define TYPE_PROC_REF(TYPE, X) (nameof(##TYPE.proc/##X))
#define GLOBAL_PROC_REF(X) (/proc/##X)
#define SECONDS * 10
