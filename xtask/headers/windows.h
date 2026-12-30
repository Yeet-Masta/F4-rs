// The Windows types that game classes hold by value, for `cargo xtask class`. Not a replacement for the SDK.
#pragma once
typedef unsigned char BYTE;
typedef unsigned short WORD;
typedef unsigned long DWORD, ULONG;
typedef long LONG, HRESULT;
typedef int BOOL, INT;
typedef unsigned int UINT;
typedef float FLOAT;
typedef long long LONGLONG, LONG_PTR, LPARAM, LRESULT;
typedef unsigned long long ULONGLONG, ULONG_PTR, DWORD_PTR, WPARAM, SIZE_T, SOCKET;
typedef void *HANDLE, *LPVOID, *PVOID, *HWND, *HINSTANCE, *HMODULE, *HDC, *HKEY, *HICON, *HCURSOR;
typedef const char *LPCSTR;
typedef const wchar_t *LPCWSTR;
typedef wchar_t WCHAR;
typedef struct _FILETIME { DWORD dwLowDateTime, dwHighDateTime; } FILETIME;
typedef union _LARGE_INTEGER { struct { DWORD LowPart; LONG HighPart; }; LONGLONG QuadPart; } LARGE_INTEGER;
typedef struct _RECT { LONG left, top, right, bottom; } RECT;
typedef struct _POINT { LONG x, y; } POINT;
typedef struct _GUID { DWORD Data1; WORD Data2, Data3; BYTE Data4[8]; } GUID;
typedef struct _OVERLAPPED { ULONG_PTR Internal, InternalHigh; DWORD Offset, OffsetHigh; HANDLE hEvent; } OVERLAPPED;
typedef struct _RTL_CRITICAL_SECTION {
    void *DebugInfo;
    LONG LockCount, RecursionCount;
    HANDLE OwningThread, LockSemaphore;
    ULONG_PTR SpinCount;
} CRITICAL_SECTION;
